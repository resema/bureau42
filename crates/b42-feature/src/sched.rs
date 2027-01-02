//! The story scheduler of G3 (SYS-37, SYS-38, SYS-41). Plain daemon code, no LLM (RC4).
//!
//! Per repository and daemon pass, for each feature in `planned` or `building`:
//! - first the rows are checked (#387): the feature's `feature.md` is on the default branch, and
//!   every `satisfied` story has a succeeded Test run in `step_runs` or the handoff its Test run
//!   left. Else one Inbox item asks the owner, and the feature keeps its state and starts
//!   nothing until the answer;
//! - a `planned` feature with stories becomes `building`;
//! - a `waiting` story becomes `ready` when every `after` story is `shipped` or `satisfied`
//!   (ASSUMPTION, owner's decision 24 Dec: `satisfied` is a story whose behaviour was already on
//!   the default branch; it has no pull request);
//! - an `exception` story is ticked once first, which takes the owner's answer;
//! - stories in `testing`, `building`, `green` or `queued` are ticked on (their runs and CI
//!   waits);
//! - `ready` stories are started alongside them, oldest first, under the cap (`story_cap` in
//!   `bureau42.toml`, default 3, ASSUMPTION);
//! - before each step that starts a run (Test, Build, Resolve) the cap and the plan window are
//!   read again (SYS-38). A slot is held by a story with a run going on (so Resolve on a
//!   `queued` story takes one) or one whose CI is waited for: `testing`, or `building` with a
//!   green commit. A story that waits for its Build, for a retry, for the owner or for the plan
//!   window holds none (#258). No more runs than the cap go on at once, across passes and
//!   features. With no slot or a held window nothing changes and a later pass asks again. The
//!   runner asks the window once more, counting the runs in flight
//!   (`b42_store::usage::guard`);
//! - with a [`StepGate`] (the daemon's, #190) the gate judges each such step by the limit of
//!   its CLI, in place of Claude's window: a step it holds takes no slot, its reason is logged
//!   once per pass, and the next story is looked at. A bug put first (F188) then holds only
//!   while the gate would let its own step start;
//! - while bureau42 is paused no story gets a slot, so no run starts and every story keeps its
//!   state; a run in flight finishes (SYS-171);
//! - a story with an unsettled question is held (SYS-142): no run starts for it and it holds no
//!   slot. A `satisfied` one is not done until the question is settled, which this scheduler
//!   does ([`StoryStepper::gate`]);
//! - a story the cap leaves without a slot is logged once per wait, and since when it has
//!   waited is kept in `stories.slot_wait_since` for the stuck-check (#259);
//! - a story whose run was refused for a reason of its own (the budget, not a hold on every run)
//!   keeps the reason in `stories.refusal` for the stuck-check, and is asked again only after
//!   every other story of the repository had its turn at a slot, the longest not asked first
//!   (#386);
//! - when every story is `shipped` or `satisfied` and CI on the default branch is green, the
//!   feature is `built` (SYS-41);
//! - when a story is `dropped` and no other story can move on, one Inbox item asks the owner
//!   how to go on (#155). ASSUMPTION, its answers: `go on without` drops the waiting stories and
//!   marks every dropped one `left_out`, which no longer keeps the feature from `built`; `drop`
//!   hands the feature to the feature lane as an exception answered `drop`. With no story
//!   `shipped` only `drop` is offered.
//!
//! A pass starts what it can and returns (Owner, 2026-12-25). Each story, and the Accept step of
//! each `built` feature, is driven by a task of its own that outlives the pass; while it lives no
//! other pass touches that story, so nothing is driven twice. A slot a task frees is taken by the
//! next pass. Independent features of a repository therefore run side by side, under the one cap.
//! The Accept step is one run per feature and takes no story slot. A task that panics gives its
//! story back. The tasks end with the process: after a restart their runs are marked `lost`
//! (`b42_runner::lost`). One process schedules a repository: the first scheduler to reach it
//! holds an advisory lock for as long as it lives (ASSUMPTION: one daemon per database).
//!
//! A story in `exception` or `dropped` is neither, so only its dependants wait (design
//! section 2); a `dropped` story also keeps the feature from `built` until the owner answers
//! `go on without`. A cycle or an unknown `after` id raises a feature exception: Cut checks
//! it, this is the defensive second check.
//!
//! "Run this story's steps" is the [`StoryStepper`] port (B2's `StoryLane`). The scheduler
//! never writes a state past `ready`; the stepper moves a story on (B3: `green` to `queued`
//! and `shipped`), and the scheduler ticks `green`, `queued` and `exception` stories too.

use crate::ports::FeatureInbox;
use crate::ports::StepGate;
use crate::shape::{DROP, Outcome, RETRY};
use crate::state::State;
use crate::store::{self, Feature};
use crate::story::{stories_after, undone_stories};
use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_bug::policy::Policy;
use b42_bug::ports::{CiStatus, CodeHost, PlanWindowHeld, RepoRef, Step};
use b42_store::agent_choice::Target;
use b42_store::usage;
use sqlx::{Connection, PgConnection, PgPool};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

pub const READY: &str = "ready";
pub const SHIPPED: &str = "shipped";
pub const SATISFIED: &str = "satisfied";
pub const WAITING: &str = "waiting";
pub const DROPPED: &str = "dropped";
/// The answer that builds a feature without its dropped stories (#155).
pub const GO_ON_WITHOUT: &str = "go on without";
/// The answers about rows that no step wrote (#387, ASSUMPTION: their names). `accept` lets them
/// stand; `reset` puts the unrun `satisfied` stories back to `waiting`; `check again`, offered
/// when only the spec is missing, looks at the default branch once more.
pub const ACCEPT_ROWS: &str = "accept";
pub const RESET_ROWS: &str = "reset";
pub const CHECK_AGAIN: &str = "check again";

/// A tick that keeps advancing stops after this many, until the next pass.
const MAX_TICKS_PER_STORY: usize = 8;

/// SQL, true when the next tick of the row of `stories` called `s` starts a run: Test, Build
/// or Resolve.
pub const NEEDS_RUN: &str = "(s.state = 'ready' \
     or (s.state = 'building' and s.green_sha is null) \
     or (s.state = 'queued' and s.queue_entry_id is null and s.input is not null))";

/// What [`Slots::take`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Taken,
    /// The cap is reached: the story waits.
    Full,
    /// A deploy, a pause, a bug put first or the plan window holds every new run.
    Held,
    /// The gate holds this story's next step; another story's may start.
    Gated,
}

/// Does one unit of work for one story (B2's `StoryLane::tick`). A story handed over is `ready`
/// or already `testing`/`building`; the stepper moves it on. Returns
/// [`PlanWindowHeld`](b42_bug::ports::PlanWindowHeld) (as an
/// error) when it needed a run and the usage guard refused: the state is then unchanged.
#[async_trait]
pub trait StoryStepper: Send + Sync {
    /// False for a stepper that does nothing: the scheduler then starts no story.
    fn enabled(&self) -> bool {
        true
    }
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome>;
    /// Write the owner's answers that are in, then say whether a question still holds the
    /// story (SYS-142).
    async fn gate(&self, _feature_id: i64, _story_id: &str) -> Result<bool> {
        Ok(false)
    }
}

/// Does one unit of work of the Accept lane for one `built` feature (G4 B2, `AcceptLane::tick`).
/// Returns [`PlanWindowHeld`](b42_bug::ports::PlanWindowHeld) (as an error) when it needed a
/// run and the usage guard refused.
#[async_trait]
pub trait AcceptStepper: Send + Sync {
    async fn tick(&self, feature_id: i64) -> Result<Outcome>;
}

pub struct Scheduler {
    pool: PgPool,
    code: Arc<dyn CodeHost>,
    inbox: Arc<dyn FeatureInbox>,
    stepper: Arc<dyn StoryStepper>,
    /// The Accept lane, when the daemon runs one (G4 B2).
    acceptor: Option<Arc<dyn AcceptStepper>>,
    window_pu: f64,
    /// Judges each step that starts a run; `None`: Claude's window does.
    gate: Option<Arc<dyn StepGate>>,
    live: Arc<Live>,
    /// The connections holding this process's lock on each repository it schedules.
    owned: tokio::sync::Mutex<HashMap<i64, PgConnection>>,
}

/// A feature and one of its stories, or its Accept step (`None`).
type Job = (i64, Option<String>);

struct Held {
    repo_id: i64,
    /// Holds one of the repository's story slots.
    slot: bool,
}

/// What this process is driving, across passes.
#[derive(Default)]
struct Live {
    jobs: Mutex<HashMap<Job, Held>>,
    /// Held over the reads of `Slots::take`, so two tasks cannot take the last slot.
    taking: tokio::sync::Mutex<()>,
    ended: Notify,
}

impl Live {
    fn jobs(&self) -> MutexGuard<'_, HashMap<Job, Held>> {
        // Nothing that can panic runs under this lock.
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The sole right to drive a job, until dropped.
struct Claim {
    live: Arc<Live>,
    job: Job,
}

impl Claim {
    /// `None` when the job is being driven already.
    fn new(live: &Arc<Live>, repo_id: i64, job: Job) -> Option<Claim> {
        match live.jobs().entry(job.clone()) {
            Entry::Occupied(_) => return None,
            Entry::Vacant(v) => v.insert(Held {
                repo_id,
                slot: false,
            }),
        };
        Some(Claim {
            live: live.clone(),
            job,
        })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "b42d: feature {}: the task of {} panicked",
                self.job.0,
                self.job.1.as_deref().unwrap_or("accept")
            );
        }
        self.live.jobs().remove(&self.job);
        self.live.ended.notify_waiters();
    }
}

struct StoryRow {
    id: String,
    after: Vec<String>,
    state: String,
    /// Dropped, and the owner said to go on without it.
    left_out: bool,
    /// `satisfied`, with a question that is not settled.
    unsettled: bool,
    /// When its run was refused last (seconds since the epoch), while it is refused.
    refused_at: Option<f64>,
}

/// A refused story, claimed by the pass and driven after all the others.
struct Refused {
    at: f64,
    ready: bool,
    claim: Claim,
}

impl StoryRow {
    /// Nothing of it is left to wait for before the feature is `built`.
    fn done(&self) -> bool {
        self.state == SHIPPED || (self.state == SATISFIED && !self.unsettled) || self.left_out
    }
}

impl Scheduler {
    pub fn new(
        pool: PgPool,
        code: Arc<dyn CodeHost>,
        inbox: Arc<dyn FeatureInbox>,
        stepper: Arc<dyn StoryStepper>,
        window_pu: f64,
    ) -> Scheduler {
        Scheduler {
            pool,
            code,
            inbox,
            stepper,
            acceptor: None,
            window_pu,
            gate: None,
            live: Arc::default(),
            owned: Default::default(),
        }
    }

    /// Drive the stories with `stepper` instead. Call before the first pass.
    pub fn with_stepper(mut self, stepper: Arc<dyn StoryStepper>) -> Scheduler {
        self.stepper = stepper;
        self
    }

    /// Also drive the Accept step of `built` features (G4 B2).
    pub fn with_acceptor(mut self, acceptor: Arc<dyn AcceptStepper>) -> Scheduler {
        self.acceptor = Some(acceptor);
        self
    }

    /// One pass over the features of `repo_id`: the stories of those that are `planned` or
    /// `building`, then the Accept step of those that are `built`. Returns once the tasks are
    /// started; it does not wait for them ([`Scheduler::idle`] does).
    pub async fn run_repo(&self, repo_id: i64) -> Result<()> {
        if !self.owns(repo_id).await? {
            return Ok(());
        }
        let stories = self.run_stories(repo_id).await;
        let accepts = self.run_accepts(repo_id).await;
        stories.and(accepts)
    }

    /// Wait until no story and no Accept step is being driven (tests).
    pub async fn idle(&self) {
        loop {
            let ended = self.live.ended.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            if self.live.jobs().is_empty() {
                return;
            }
            ended.await;
        }
    }

    /// Take, or still hold, the lock that makes this process the scheduler of `repo_id`. The
    /// connection is taken out of the pool and kept: the lock ends with it.
    async fn owns(&self, repo_id: i64) -> Result<bool> {
        let mut owned = self.owned.lock().await;
        if let Some(c) = owned.get_mut(&repo_id) {
            if c.ping().await.is_ok() {
                return Ok(true);
            }
            owned.remove(&repo_id);
        }
        let mut c = self.pool.acquire().await?.detach();
        let got: bool = sqlx::query_scalar(
            "select pg_try_advisory_lock(hashtext(current_schema() || ':schedule'), $1)",
        )
        .bind(repo_id as i32)
        .fetch_one(&mut c)
        .await?;
        if got {
            owned.insert(repo_id, c);
        }
        Ok(got)
    }

    /// Drive the Accept step of every `built` feature of `repo_id` that is not driven already,
    /// and of every `accepted` one whose issue is still to be closed (#319).
    async fn run_accepts(&self, repo_id: i64) -> Result<()> {
        let Some(acceptor) = &self.acceptor else {
            return Ok(());
        };
        // Also every feature whose Accept step has an open undo (ADR-0034).
        let ids: Vec<i64> = sqlx::query_scalar(
            "select f.id from features f left join accepts a on a.feature_id = f.id \
             where f.repo_id = $1 and (f.state = 'built' or (f.state = 'accepted' \
             and a.pr_number is not null and not a.issue_closed) or exists \
             (select 1 from auto_undos u join auto_decisions d on d.number = u.decision \
             where u.state in ('requested', 'reverting') \
             and d.thing = 'acceptance ' || f.id)) order by f.id",
        )
        .bind(repo_id)
        .fetch_all(&self.pool)
        .await?;
        for id in ids {
            if let Some(claim) = Claim::new(&self.live, repo_id, (id, None)) {
                tokio::spawn(drive_accept(acceptor.clone(), claim));
            }
        }
        Ok(())
    }

    async fn run_stories(&self, repo_id: i64) -> Result<()> {
        // A wait ends also without a slot: the story, or its feature, moved on.
        sqlx::query(&format!(
            "update stories s set slot_wait_since = null from features f \
             where f.id = s.feature_id and f.repo_id = $1 and s.slot_wait_since is not null \
             and not (f.state in ('planned', 'building') and {NEEDS_RUN})"
        ))
        .bind(repo_id)
        .execute(&self.pool)
        .await?;
        // So does a refusal.
        sqlx::query(&format!(
            "update stories s set refusal = null, refused_since = null, refused_at = null \
             from features f \
             where f.id = s.feature_id and f.repo_id = $1 and s.refused_at is not null \
             and not (f.state in ('planned', 'building') and {NEEDS_RUN})"
        ))
        .bind(repo_id)
        .execute(&self.pool)
        .await?;
        // Also every feature with an open undo of a story (ADR-0034), in any state.
        let ids: Vec<i64> = sqlx::query_scalar(
            "select id from features f where repo_id = $1 and (state in ('planned', 'building') \
             or exists (select 1 from stories s join auto_decisions d \
             on d.thing = 'story ' || s.feature_id || '/' || s.story_id \
             join auto_undos u on u.decision = d.number \
             where s.feature_id = f.id and u.state in ('requested', 'reverting'))) order by id",
        )
        .bind(repo_id)
        .fetch_all(&self.pool)
        .await?;
        if ids.is_empty() {
            return Ok(());
        }
        let (id, name, github, default_branch): (i64, String, String, String) =
            sqlx::query_as("select id, name, github, default_branch from repos where id = $1")
                .bind(repo_id)
                .fetch_one(&self.pool)
                .await
                .context("unknown repo")?;
        let repo = RepoRef {
            id,
            name,
            github,
            default_branch,
        };
        let toml = self
            .code
            .read_file(&repo, &repo.default_branch, "bureau42.toml")
            .await?;
        let cap = Policy::from_toml(toml.as_deref())?.story_cap;
        let slots = Arc::new(Slots {
            pool: self.pool.clone(),
            live: self.live.clone(),
            repo_id: repo.id,
            repo: repo.name.clone(),
            window_pu: self.window_pu,
            gate: self.gate.clone(),
            cap,
            logged: AtomicBool::default(),
            reasons: Mutex::default(),
        });
        let mut refused = Vec::new();
        for id in ids {
            if let Err(e) = self.feature(id, &repo, &slots, &mut refused).await {
                eprintln!("b42d: scheduler, feature {id}: {e:#}");
            }
        }
        self.drive_refused(&slots, refused).await
    }

    /// Ask the refused stories again, now that every other story had its turn at a slot.
    async fn drive_refused(&self, slots: &Arc<Slots>, mut refused: Vec<Refused>) -> Result<()> {
        refused.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut full = false;
        for Refused { ready, claim, .. } in refused {
            // In flight: its task asks for a slot itself, before the run.
            if ready {
                let (feature_id, Some(story_id)) = &claim.job else {
                    continue;
                };
                if held(self.stepper.as_ref(), *feature_id, story_id).await {
                    slots.forget_refusal(*feature_id, story_id).await?;
                    continue;
                }
                match self.start(slots, &claim, full).await? {
                    Slot::Taken => {}
                    Slot::Full => {
                        full = true;
                        continue;
                    }
                    Slot::Held | Slot::Gated => continue,
                }
            }
            tokio::spawn(drive(self.stepper.clone(), slots.clone(), claim));
        }
        Ok(())
    }

    async fn stories(&self, feature_id: i64) -> Result<Vec<StoryRow>> {
        type Row = (String, Vec<String>, String, bool, Option<f64>);
        let rows: Vec<Row> = sqlx::query_as(
            "select story_id, after, state, left_out, \
             extract(epoch from refused_at)::float8 from stories where feature_id = $1 \
             order by position",
        )
        .bind(feature_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, after, state, left_out, refused_at)| StoryRow {
                id,
                after,
                state,
                left_out,
                unsettled: false,
                refused_at,
            })
            .collect())
    }

    async fn feature(
        &self,
        id: i64,
        repo: &RepoRef,
        slots: &Arc<Slots>,
        refused: &mut Vec<Refused>,
    ) -> Result<()> {
        let mut f = store::get(&self.pool, id).await?.context("no feature")?;
        let mut stories = self.stories(id).await?;
        if stories.is_empty() || !self.rows_hold(&f, repo).await? {
            return Ok(());
        }
        // A `reset` may just have changed them.
        stories = self.stories(id).await?;
        if f.state()? == State::Planned {
            f.transition(State::Building)?;
            store::save(&self.pool, &f).await?;
        }
        if let Err(m) = check_dag(&stories) {
            return self
                .raise(
                    &mut f,
                    "the story schedule",
                    "The story plan cannot be scheduled",
                    m,
                )
                .await;
        }

        // An open undo is the story lane's in place of its next tick, and takes no slot. The
        // stories after it start nothing and merge nothing (ADR-0034).
        let undone = undone_stories(&self.pool, id).await?;
        let held_back: HashSet<String> = stories_after(&self.pool, id, &undone)
            .await?
            .into_iter()
            .collect();
        for story in &undone {
            if let Some(claim) = Claim::new(&self.live, repo.id, (id, Some(story.clone()))) {
                tokio::spawn(drive_undo(self.stepper.clone(), claim));
            }
        }
        if !matches!(f.state()?, State::Planned | State::Building) {
            return Ok(());
        }
        // A queued one is ticked, which takes it out of the queue.
        for s in stories
            .iter()
            .filter(|s| s.state == "queued" && held_back.contains(&s.id))
        {
            if let Some(_claim) = Claim::new(&self.live, repo.id, (id, Some(s.id.clone()))) {
                tick(self.stepper.as_ref(), id, &s.id).await;
            }
        }

        // No lane ticks a `satisfied` story: settle its questions here.
        for s in stories.iter_mut().filter(|s| s.state == SATISFIED) {
            s.unsettled = match Claim::new(&self.live, repo.id, (id, Some(s.id.clone()))) {
                Some(_claim) => held(self.stepper.as_ref(), id, &s.id).await,
                // Its task has not ended yet: a later pass looks.
                None => true,
            };
        }

        // waiting -> ready: every `after` story is shipped or satisfied, with no open question.
        let shipped: HashSet<String> = stories
            .iter()
            .filter(|s| s.state == SHIPPED || (s.state == SATISFIED && !s.unsettled))
            .map(|s| s.id.clone())
            .collect();
        for s in stories.iter_mut().filter(|s| s.state == WAITING) {
            if !held_back.contains(&s.id) && s.after.iter().all(|a| shipped.contains(a)) {
                sqlx::query(
                    "update stories set state = $3 where feature_id = $1 and story_id = $2",
                )
                .bind(id)
                .bind(&s.id)
                .bind(READY)
                .execute(&self.pool)
                .await?;
                s.state = READY.into();
            }
        }

        if undone.is_empty() && stories.iter().all(StoryRow::done) {
            return self.built(&mut f, repo).await;
        }

        // A story is dropped and no other can move on: every unfinished one waits for it.
        // A story may also wait for an answer: then nothing is stuck yet.
        let stuck = undone.is_empty()
            && stories.iter().any(|s| s.state == DROPPED)
            && !stories.iter().any(|s| s.unsettled)
            && stories
                .iter()
                .all(|s| [SHIPPED, SATISFIED, DROPPED, WAITING].contains(&s.state.as_str()));
        if stuck {
            return self.after_drop(&mut f, repo, &stories).await;
        }

        // Exceptions first: this tick runs no agent, it takes the owner's answer. A retry puts
        // the story back into a state that is driven (or started, under the cap) below.
        let mut answered = false;
        for s in stories
            .iter()
            .filter(|s| s.state == "exception" && !undone.contains(&s.id))
        {
            let Some(claim) = Claim::new(&self.live, repo.id, (id, Some(s.id.clone()))) else {
                continue;
            };
            // Read again under the claim: a task may have moved the story since.
            let still: bool = sqlx::query_scalar(
                "select state = 'exception' from stories where feature_id = $1 and story_id = $2",
            )
            .bind(id)
            .bind(&s.id)
            .fetch_one(&self.pool)
            .await?;
            if still {
                answered |= tick(self.stepper.as_ref(), id, &s.id).await == Some(Outcome::Advanced);
            }
            drop(claim);
        }
        if answered {
            stories = self.stories(id).await?;
        }

        // In flight: their CI waits go on whatever the window says; a step that needs a new
        // run waits for a slot and an open window (`Slots`).
        // Each story is driven in its own task, so one story's run does not hold up another's.
        for s in stories.iter().filter(|s| {
            matches!(
                s.state.as_str(),
                "testing" | "building" | "green" | "queued"
            ) && !undone.contains(&s.id)
                && !held_back.contains(&s.id)
        }) {
            if let Some(claim) = Claim::new(&self.live, repo.id, (id, Some(s.id.clone()))) {
                match s.refused_at {
                    Some(at) => refused.push(Refused {
                        at,
                        ready: false,
                        claim,
                    }),
                    None => {
                        tokio::spawn(drive(self.stepper.clone(), slots.clone(), claim));
                    }
                }
            }
        }

        // Ready stories, started while there is a slot and the window is open.
        if self.stepper.enabled() {
            // Once the cap is reached, the younger stories wait too: none overtakes.
            let mut full = false;
            for s in stories.iter().filter(|s| {
                s.state == READY && !undone.contains(&s.id) && !held_back.contains(&s.id)
            }) {
                let Some(claim) = Claim::new(&self.live, repo.id, (id, Some(s.id.clone()))) else {
                    continue;
                };
                if let Some(at) = s.refused_at {
                    refused.push(Refused {
                        at,
                        ready: true,
                        claim,
                    });
                    continue;
                }
                // A held story takes no slot, and the next one is looked at.
                if held(self.stepper.as_ref(), id, &s.id).await {
                    continue;
                }
                match self.start(slots, &claim, full).await? {
                    Slot::Taken => {
                        tokio::spawn(drive(self.stepper.clone(), slots.clone(), claim));
                    }
                    Slot::Full => full = true,
                    Slot::Held => break,
                    Slot::Gated => {}
                }
            }
        }
        Ok(())
    }

    /// Whether the rows of a `planned` or `building` feature can be what a step wrote (#387).
    /// If not, the owner is asked once, and nothing is done with the feature until the answer.
    async fn rows_hold(&self, f: &Feature, repo: &RepoRef) -> Result<bool> {
        let item: Option<i64> =
            sqlx::query_scalar("select rows_item_id from features where id = $1")
                .bind(f.id)
                .fetch_one(&self.pool)
                .await?;
        if let Some(item) = item {
            let Some(a) = self.inbox.answer(item).await? else {
                return Ok(false);
            };
            self.answer_rows(f, repo, &a.option).await?;
        }
        let no_spec = self.spec_missing(f, repo).await?;
        let unrun = self.unrun_satisfied(f.id).await?;
        if !no_spec && unrun.is_empty() {
            return Ok(true);
        }
        self.ask_about_rows(f, repo, no_spec, &unrun).await?;
        Ok(false)
    }

    /// The feature's spec is not on the default branch, and the owner has not accepted that.
    async fn spec_missing(&self, f: &Feature, repo: &RepoRef) -> Result<bool> {
        let accepted: bool = sqlx::query_scalar("select spec_accepted from features where id = $1")
            .bind(f.id)
            .fetch_one(&self.pool)
            .await?;
        if accepted {
            return Ok(false);
        }
        let spec = self
            .code
            .read_file(repo, &repo.default_branch, &spec_path(f.issue_number))
            .await?;
        Ok(spec.is_none())
    }

    /// The `satisfied` stories that no Test run stands behind.
    async fn unrun_satisfied(&self, feature_id: i64) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "select s.story_id from stories s where s.feature_id = $1 and s.state = $2 \
             and not s.run_accepted and s.handoff_step is distinct from 'test' \
             and not exists (select 1 from step_runs r where r.feature_id = s.feature_id \
             and r.story_id = s.story_id and r.step = 'test' and r.status = 'succeeded') \
             order by s.position",
        )
        .bind(feature_id)
        .bind(SATISFIED)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn ask_about_rows(
        &self,
        f: &Feature,
        repo: &RepoRef,
        no_spec: bool,
        unrun: &[String],
    ) -> Result<()> {
        let n = f.issue_number;
        let mut found = String::new();
        if no_spec {
            found.push_str(&format!(
                "- it is {}, but {} is not on {}\n",
                f.state,
                spec_path(n),
                repo.default_branch
            ));
        }
        if !unrun.is_empty() {
            found.push_str(&format!(
                "- satisfied, but no Test run stands behind them: {}\n",
                unrun.join(", ")
            ));
        }
        let (again, does) = if unrun.is_empty() {
            (CHECK_AGAIN, "look for the spec once more".to_owned())
        } else {
            (
                RESET_ROWS,
                "these stories are waiting again, so that a Test run judges them".to_owned(),
            )
        };
        let body = format!(
            "Feature F{n} \"{}\" is held: it has rows that no step wrote.\n\n\
             {found}\n\
             Its state was probably changed by hand. It stays as it is and nothing of it starts \
             until you answer.\n\n\
             What each option does:\n\
             - {again}: {does}\n\
             - {ACCEPT_ROWS}: what is listed above stands, and the feature goes on\n",
            f.title
        );
        let id = self
            .inbox
            .raise(
                "exception",
                &format!("feature #{n}"),
                &format!("F{n}: rows that no step wrote"),
                &body,
                &[again, ACCEPT_ROWS],
            )
            .await?;
        sqlx::query("update features set rows_item_id = $2 where id = $1")
            .bind(f.id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Act on the owner's answer about the rows, and forget the item.
    async fn answer_rows(&self, f: &Feature, repo: &RepoRef, option: &str) -> Result<()> {
        match option {
            ACCEPT_ROWS => {
                let no_spec = self.spec_missing(f, repo).await?;
                let unrun = self.unrun_satisfied(f.id).await?;
                sqlx::query(
                    "update features set spec_accepted = spec_accepted or $2 where id = $1",
                )
                .bind(f.id)
                .bind(no_spec)
                .execute(&self.pool)
                .await?;
                sqlx::query(
                    "update stories set run_accepted = true \
                     where feature_id = $1 and story_id = any($2)",
                )
                .bind(f.id)
                .bind(&unrun)
                .execute(&self.pool)
                .await?;
            }
            RESET_ROWS => {
                let unrun = self.unrun_satisfied(f.id).await?;
                sqlx::query(
                    "update stories set state = $3, shipped_at = null \
                     where feature_id = $1 and story_id = any($2)",
                )
                .bind(f.id)
                .bind(&unrun)
                .bind(WAITING)
                .execute(&self.pool)
                .await?;
            }
            CHECK_AGAIN => {}
            other => anyhow::bail!("unknown answer {other:?} about the rows of a feature"),
        }
        sqlx::query("update features set rows_item_id = null where id = $1")
            .bind(f.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Take a slot for a `ready` story and stamp its start (SYS-37).
    async fn start(&self, slots: &Slots, claim: &Claim, full: bool) -> Result<Slot> {
        let slot = slots.take(claim, full).await?;
        if slot != Slot::Taken {
            return Ok(slot);
        }
        sqlx::query(
            "update stories set started_at = coalesce(started_at, now()) \
             where feature_id = $1 and story_id = $2",
        )
        .bind(claim.job.0)
        .bind(&claim.job.1)
        .execute(&self.pool)
        .await?;
        Ok(Slot::Taken)
    }

    /// Ask the owner, once, how a feature with a dropped story goes on, and act on the answer
    /// (#155). The feature stays `building` while the item is open.
    async fn after_drop(
        &self,
        f: &mut Feature,
        repo: &RepoRef,
        stories: &[StoryRow],
    ) -> Result<()> {
        let Some(item) = f.inbox_item_id else {
            return self.ask_after_drop(f, stories).await;
        };
        let Some(a) = self.inbox.answer(item).await? else {
            return Ok(());
        };
        match a.option.as_str() {
            GO_ON_WITHOUT => {
                sqlx::query(
                    "update stories set state = $2, left_out = true \
                     where feature_id = $1 and state not in ($3, $4)",
                )
                .bind(f.id)
                .bind(DROPPED)
                .bind(SHIPPED)
                .bind(SATISFIED)
                .execute(&self.pool)
                .await?;
                f.inbox_item_id = None;
                store::save(&self.pool, f).await?;
                self.built(f, repo).await
            }
            // Dropping closes the pull request and the issue, which is the feature lane's: it
            // takes the answer of this same item from the `exception` state.
            DROP => {
                f.transition(State::Exception)?;
                store::save(&self.pool, f).await
            }
            other => anyhow::bail!("unknown answer {other:?} about the dropped story of a feature"),
        }
    }

    async fn ask_after_drop(&self, f: &mut Feature, stories: &[StoryRow]) -> Result<()> {
        let names = |state: &str| {
            let ids: Vec<&str> = stories
                .iter()
                .filter(|s| s.state == state)
                .map(|s| s.id.as_str())
                .collect();
            ids.join(", ")
        };
        let (dropped, waiting) = (names(DROPPED), names(WAITING));
        let n = f.issue_number;
        let waits = if waiting.is_empty() {
            "No story waits for it.".to_owned()
        } else {
            format!("Waiting for it, directly or through others: {waiting}.")
        };
        let go_on = stories.iter().any(|s| s.state == SHIPPED);
        let mut body = format!(
            "Feature F{n} \"{}\" cannot be accepted as planned.\n\n\
             Dropped: {dropped}.\n{waits}\nNo other story can move on.\n\n\
             What each option does:\n",
            f.title
        );
        let mut options = Vec::new();
        if go_on {
            body.push_str(&format!(
                "- {GO_ON_WITHOUT}: the waiting stories are dropped too; the feature is built \
                 with the stories that shipped, and Accept runs\n"
            ));
            options.push(GO_ON_WITHOUT);
        }
        body.push_str(&format!("- {DROP}: the feature is dropped\n"));
        options.push(DROP);
        let id = self
            .inbox
            .raise(
                "exception",
                &format!("feature #{n}"),
                &format!("F{n}: how to go on without {dropped}?"),
                &body,
                &options,
            )
            .await?;
        f.inbox_item_id = Some(id);
        store::save(&self.pool, f).await
    }

    /// Every story is shipped, satisfied or left out: `built` once CI on the default branch is
    /// green (SYS-41).
    async fn built(&self, f: &mut Feature, repo: &RepoRef) -> Result<()> {
        // ASSUMPTION: "main" is judged at the merge commit of the story shipped last. When no
        // story shipped (all satisfied) there is no merge commit: ASSUMPTION, main is judged at
        // its current head (the branch name stands for the commit when asking the forge).
        let pr: Option<i32> = sqlx::query_scalar(
            "select pr_number from stories where feature_id = $1 and pr_number is not null \
             and state = 'shipped' order by shipped_at desc nulls last, position desc limit 1",
        )
        .bind(f.id)
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        let sha = match pr {
            Some(pr) => match self.code.pr_merge_sha(repo, pr).await? {
                Some(sha) => sha,
                None => return Ok(()),
            },
            None => {
                let any_shipped: bool = sqlx::query_scalar(
                    "select exists(select 1 from stories where feature_id = $1 \
                     and state = 'shipped')",
                )
                .bind(f.id)
                .fetch_one(&self.pool)
                .await?;
                if any_shipped {
                    eprintln!(
                        "b42d: feature {}: shipped stories have no pull request number",
                        f.id
                    );
                    return Ok(());
                }
                repo.default_branch.clone()
            }
        };
        match self.code.main_ci_status(repo, &sha).await? {
            CiStatus::Success { .. } => {
                f.detail.clear();
                f.transition(State::Built)?;
                store::save(&self.pool, f).await
            }
            // #182: CI that did not start says nothing about `main`.
            CiStatus::Pending | CiStatus::NotStarted { .. } => Ok(()),
            // ASSUMPTION: a red `main` after the last story shipped is an exception for the
            // owner (Resolve is B3's, for story PRs only).
            other => {
                let text = format!(
                    "CI on {} at {sha} is not green: {other:?}",
                    repo.default_branch
                );
                self.raise(
                    f,
                    "the check of main",
                    "CI on main is red after the last story",
                    text,
                )
                .await
            }
        }
    }

    /// Stop the feature with an Inbox exception; `retry` returns to `building`.
    async fn raise(&self, f: &mut Feature, step: &str, title: &str, text: String) -> Result<()> {
        let n = f.issue_number;
        let body = format!(
            "Feature F{n} \"{}\" stopped.\n\n\
             What happened: {title}.\n\n\
             What was tried: {step} ran. The error text:\n\n{text}\n\n\
             What each option does:\n\
             - {RETRY}: schedule the stories again\n\
             - {DROP}: the feature is dropped\n",
            f.title
        );
        let id = self
            .inbox
            .raise(
                "exception",
                &format!("feature #{n}"),
                &format!("F{n}: {title}"),
                &body,
                &[RETRY, DROP],
            )
            .await?;
        f.inbox_item_id = Some(id);
        f.detail = text;
        f.transition(State::Exception)?;
        store::save(&self.pool, f).await
    }
}

/// The spec of feature issue `n`, on the default branch.
fn spec_path(n: i32) -> String {
    format!("docs/features/{n}/feature.md")
}

/// One tick of one story. An error is logged and gives `None`; the story keeps its state (the
/// stepper raises its own exceptions).
async fn tick(stepper: &dyn StoryStepper, feature_id: i64, story_id: &str) -> Option<Outcome> {
    match stepper.tick(feature_id, story_id).await {
        Ok(o) => Some(o),
        // Also a held plan window (SYS-38), which is no failure: its text says why the story
        // waits, and the next pass asks again.
        Err(e) => {
            eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
            None
        }
    }
}

/// Whether a question holds the story. An error is logged and holds it until a later pass.
async fn held(stepper: &dyn StoryStepper, feature_id: i64, story_id: &str) -> bool {
    stepper
        .gate(feature_id, story_id)
        .await
        .unwrap_or_else(|e| {
            eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
            true
        })
}

/// Tick one story until it stops advancing, or its next step is a run that has to wait.
async fn drive(stepper: Arc<dyn StoryStepper>, slots: Arc<Slots>, claim: Claim) {
    let (feature_id, Some(story_id)) = &claim.job else {
        return;
    };
    for _ in 0..MAX_TICKS_PER_STORY {
        let go = match slots.runs_next(*feature_id, story_id).await {
            // Only this task adds questions to the story, so none appears after the gate.
            Ok(true) if held(stepper.as_ref(), *feature_id, story_id).await => break,
            Ok(true) => slots.take(&claim, false).await.map(|s| s == Slot::Taken),
            Ok(false) => Ok(true),
            Err(e) => Err(e),
        };
        match go {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => {
                eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
                break;
            }
        }
        let ticked = stepper.tick(*feature_id, story_id).await;
        if let Err(e) = slots
            .note_refusal(*feature_id, story_id, ticked.as_ref().err())
            .await
        {
            eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
        }
        match ticked {
            Ok(Outcome::Advanced) => {}
            Ok(_) => break,
            Err(e) => {
                eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
                break;
            }
        }
    }
}

/// Tick a story with an open undo until it stops advancing. An undo runs no step.
async fn drive_undo(stepper: Arc<dyn StoryStepper>, claim: Claim) {
    let (feature_id, Some(story_id)) = &claim.job else {
        return;
    };
    for _ in 0..MAX_TICKS_PER_STORY {
        if tick(stepper.as_ref(), *feature_id, story_id).await != Some(Outcome::Advanced) {
            break;
        }
    }
}

/// Tick the Accept lane of one `built` feature until it stops advancing.
async fn drive_accept(acceptor: Arc<dyn AcceptStepper>, claim: Claim) {
    let id = claim.job.0;
    for _ in 0..MAX_TICKS_PER_STORY {
        match acceptor.tick(id).await {
            Ok(Outcome::Advanced) => {}
            Ok(_) => break,
            Err(e) => {
                eprintln!("b42d: accept {id}: {e:#}");
                break;
            }
        }
    }
}

/// The bug put first (F188) whose own next step `gate` holds now, if there is one: while it
/// waits it holds no other run (#190).
pub async fn waiting_bug_first(pool: &PgPool, gate: &dyn StepGate) -> Result<Option<i64>> {
    let chosen: Option<(i64, String)> =
        sqlx::query_as("select b.id, b.state from bug_first f join bugs b on b.id = f.bug_id")
            .fetch_optional(pool)
            .await
            .context("cannot read the chosen bug")?;
    let Some((bug_id, state)) = chosen else {
        return Ok(None);
    };
    // As `b42_store::first::waits_for` picks it.
    let step = if state == "recorded" {
        Step::Reproduce
    } else {
        Step::Fix
    };
    Ok(gate
        .waits_of(step, Target::Bug(bug_id))
        .await?
        .map(|_| bug_id))
}

/// The cap and the plan window, asked before each step that starts a run. One per pass; the
/// slots themselves are in `Live`.
struct Slots {
    pool: PgPool,
    live: Arc<Live>,
    repo_id: i64,
    repo: String,
    window_pu: f64,
    gate: Option<Arc<dyn StepGate>>,
    cap: usize,
    /// The held window is logged once per pass.
    logged: AtomicBool,
    /// The gate's reasons logged in this pass.
    reasons: Mutex<HashSet<String>>,
}

impl Slots {
    /// True when the next tick of the story starts a run: Test, Build or Resolve.
    async fn runs_next(&self, feature_id: i64, story_id: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(&format!(
            "select {NEEDS_RUN} from stories s where s.feature_id = $1 and s.story_id = $2"
        ))
        .bind(feature_id)
        .bind(story_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Keep why the story's run was refused, or forget it when the tick was not refused. A
    /// refusal while every run is held is not the story's own: nothing changes.
    async fn note_refusal(
        &self,
        feature_id: i64,
        story_id: &str,
        error: Option<&anyhow::Error>,
    ) -> Result<()> {
        let Some(why) = error.and_then(|e| e.downcast_ref::<PlanWindowHeld>()) else {
            return self.forget_refusal(feature_id, story_id).await;
        };
        if self.held_for_all().await?
            || (self.gate.is_none() && usage::plan_window(&self.pool, self.window_pu).await?.held())
        {
            return Ok(());
        }
        self.record_refusal(feature_id, story_id, &why.0).await
    }

    async fn record_refusal(&self, feature_id: i64, story_id: &str, why: &str) -> Result<()> {
        sqlx::query(
            "update stories set refusal = $3, refused_since = coalesce(refused_since, now()), \
             refused_at = now(), slot_wait_since = null where feature_id = $1 and story_id = $2",
        )
        .bind(feature_id)
        .bind(story_id)
        .bind(why)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn forget_refusal(&self, feature_id: i64, story_id: &str) -> Result<()> {
        sqlx::query(
            "update stories set refusal = null, refused_since = null, refused_at = null \
             where feature_id = $1 and story_id = $2 and refused_at is not null",
        )
        .bind(feature_id)
        .bind(story_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn held_for_all(&self) -> Result<bool> {
        // SYS-64: no story starts while a deploy holds new steps.
        // SYS-171: nor while bureau42 is paused, also not the next run of a story with a slot.
        if b42_store::hold::held(&self.pool).await?.is_some()
            || b42_store::pause::current(&self.pool).await?.is_some()
        {
            return Ok(true);
        }
        // F188: nor while a bug put first holds other runs.
        if !b42_store::first::holds(&self.pool).await? {
            return Ok(false);
        }
        // With a gate, only while the bug's own step could start.
        match &self.gate {
            Some(gate) => Ok(waiting_bug_first(&self.pool, gate.as_ref())
                .await?
                .is_none()),
            None => Ok(true),
        }
    }

    /// Whether a run of the claimed story may start now (SYS-37, SYS-38); takes its slot if so.
    /// The slot is free again when the claim drops. Notes when the story's wait for a slot
    /// begins and ends.
    async fn take(&self, claim: &Claim, full: bool) -> Result<Slot> {
        let _taking = self.live.taking.lock().await;
        if self.held_for_all().await? {
            return Ok(Slot::Held);
        }
        if let Some(gate) = &self.gate {
            if self.gated(gate.as_ref(), claim).await? {
                return Ok(Slot::Gated);
            }
        } else if let window = usage::plan_window(&self.pool, self.window_pu).await?
            && window.held()
        {
            if !self.logged.swap(true, Ordering::Relaxed) {
                let why = match (window.week_hold(), &window.usage_limit) {
                    (Some(week), _) => format!(": {week}, free {}", week.frees_at),
                    (None, Some(hit)) => format!(": {hit}"),
                    (None, None) => String::new(),
                };
                eprintln!(
                    "b42d: repo {}: plan window held, no story run starts (SYS-38){why}",
                    self.repo
                );
            }
            return Ok(Slot::Held);
        }
        // An older story in this pass already reached the cap (SYS-37).
        if full {
            self.waits(claim).await?;
            return Ok(Slot::Full);
        }
        let (features, stories): (Vec<i64>, Vec<String>) = {
            let jobs = self.live.jobs();
            if jobs.get(&claim.job).is_some_and(|h| h.slot) {
                return Ok(Slot::Taken);
            }
            jobs.iter()
                .filter(|(_, h)| h.slot && h.repo_id == self.repo_id)
                .filter_map(|((f, s), _)| Some((*f, s.clone()?)))
                .unzip()
        };
        // Without a run, a story holds a slot only while its CI is waited for (#258). One that
        // waits for its Build (also a retry of it) holds none, nor does a held one (SYS-142).
        let others: i64 = sqlx::query_scalar(
            "select count(*) from stories s join features f on f.id = s.feature_id \
             where f.repo_id = $1 \
             and (s.state = 'testing' or (s.state = 'building' and s.green_sha is not null)) \
             and not exists (select 1 from questions q where q.feature_id = s.feature_id \
             and q.story_id = s.story_id and q.settled_at is null) \
             and (s.feature_id, s.story_id) not in (select * from unnest($2::bigint[], $3::text[]))",
        )
        .bind(self.repo_id)
        .bind(&features)
        .bind(&stories)
        .fetch_one(&self.pool)
        .await?;
        if others as usize + stories.len() >= self.cap {
            self.waits(claim).await?;
            return Ok(Slot::Full);
        }
        sqlx::query(
            "update stories set slot_wait_since = null \
             where feature_id = $1 and story_id = $2 and slot_wait_since is not null",
        )
        .bind(claim.job.0)
        .bind(&claim.job.1)
        .execute(&self.pool)
        .await?;
        if let Some(h) = self.live.jobs().get_mut(&claim.job) {
            h.slot = true;
        }
        Ok(Slot::Taken)
    }

    /// Whether `gate` holds the claimed story's next run; logs each reason once per pass.
    async fn gated(&self, gate: &dyn StepGate, claim: &Claim) -> Result<bool> {
        let (feature_id, Some(story_id)) = &claim.job else {
            return Ok(false);
        };
        let state: String =
            sqlx::query_scalar("select state from stories where feature_id = $1 and story_id = $2")
                .bind(feature_id)
                .bind(story_id)
                .fetch_one(&self.pool)
                .await?;
        // The states of `NEEDS_RUN`.
        let step = match state.as_str() {
            READY => Step::Test,
            "building" => Step::Build,
            _ => Step::Resolve,
        };
        let of = Target::Story(*feature_id, story_id.clone());
        let Some(why) = gate.waits_of(step, of).await? else {
            return Ok(false);
        };
        self.record_refusal(*feature_id, story_id, &why).await?;
        let new = self
            .reasons
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(why.clone());
        if new {
            eprintln!(
                "b42d: repo {}: a story run waits (SYS-122): {why}",
                self.repo
            );
        }
        Ok(true)
    }

    /// Note that the claimed story waits for a slot: the time and the log line, once per wait.
    async fn waits(&self, claim: &Claim) -> Result<()> {
        let began = sqlx::query(
            "update stories set slot_wait_since = now() \
             where feature_id = $1 and story_id = $2 and slot_wait_since is null",
        )
        .bind(claim.job.0)
        .bind(&claim.job.1)
        .execute(&self.pool)
        .await?
        .rows_affected();
        if let (1, Some(story)) = (began, &claim.job.1) {
            eprintln!(
                "b42d: story {}/{story}: waits for a story slot, the cap of {} is reached (SYS-37)",
                claim.job.0, self.cap
            );
        }
        Ok(())
    }
}

impl Scheduler {
    /// Judge each step that starts a run by `gate`, not by Claude's window (#190, SYS-122).
    pub fn with_gate(mut self, gate: Arc<dyn StepGate>) -> Scheduler {
        self.gate = Some(gate);
        self
    }
}

/// Unknown `after` ids and cycles (Kahn's algorithm); `Err` has the reason.
fn check_dag(stories: &[StoryRow]) -> std::result::Result<(), String> {
    let ids: HashSet<&str> = stories.iter().map(|s| s.id.as_str()).collect();
    for s in stories {
        for a in &s.after {
            if !ids.contains(a.as_str()) {
                return Err(format!("story {:?} comes after unknown story {a:?}", s.id));
            }
        }
    }
    let mut left: HashMap<&str, usize> = stories
        .iter()
        .map(|s| {
            let uniq: HashSet<&String> = s.after.iter().collect();
            (s.id.as_str(), uniq.len())
        })
        .collect();
    let mut queue: Vec<&str> = left
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(k, _)| *k)
        .collect();
    let mut done = 0;
    while let Some(id) = queue.pop() {
        done += 1;
        for s in stories.iter().filter(|s| s.after.iter().any(|a| a == id)) {
            let n = left.get_mut(s.id.as_str()).unwrap();
            *n -= 1;
            if *n == 0 {
                queue.push(s.id.as_str());
            }
        }
    }
    if done == stories.len() {
        Ok(())
    } else {
        let mut stuck: Vec<&str> = left
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(k, _)| *k)
            .collect();
        stuck.sort();
        Err(format!(
            "the stories {stuck:?} depend on each other in a cycle"
        ))
    }
}
