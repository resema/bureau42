//! The story scheduler of G3 (SYS-37, SYS-38, SYS-41). Plain daemon code, no LLM (RC4).
//!
//! Per repository and daemon pass, for each feature in `planned` or `building`:
//! - a `planned` feature with stories becomes `building`;
//! - a `waiting` story becomes `ready` when every `after` story is `shipped` or `satisfied`
//!   (ASSUMPTION, owner's decision 24 Dec: `satisfied` is a story whose behaviour was already on
//!   the default branch; it has no pull request);
//! - an `exception` story is ticked once first, which takes the owner's answer;
//! - stories in `testing`, `building`, `green` or `queued` are ticked on (their runs and CI
//!   waits), all of a feature's at once;
//! - `ready` stories are started alongside them, oldest first, under the cap (`story_cap` in
//!   `bureau42.toml`, default 3, ASSUMPTION);
//! - before each step that starts a run (Test, Build, Resolve) the cap and the plan window are
//!   read again (SYS-38). A slot is a story that is `testing` or `building` in the repository,
//!   or one with a run going on (so Resolve on a `queued` story takes one); no more runs than
//!   the cap go on at once. With no slot or a held window nothing changes and the next pass
//!   asks again. ASSUMPTION: a run in flight adds no usage to the window until it reports it,
//!   so runs started together can pass 85 % by their own usage;
//! - when every story is `shipped` or `satisfied` and CI on the default branch is green, the
//!   feature is `built` (SYS-41).
//!
//! A story in `exception` or `dropped` is neither, so only its dependants wait (design
//! section 2); a `dropped` story also keeps the feature from `built` (ASSUMPTION: the Inbox
//! item that would let the owner mark it built anyway is an open point, not built). A cycle or an unknown `after` id raises a feature exception: Cut checks
//! it, this is the defensive second check.
//!
//! "Run this story's steps" is the [`StoryStepper`] port (B2's `StoryLane`). The scheduler
//! never writes a state past `ready`; the stepper moves a story on (B3: `green` to `queued`
//! and `shipped`), and the scheduler ticks `green`, `queued` and `exception` stories too.

use crate::ports::FeatureInbox;
use crate::shape::{DROP, Outcome, RETRY};
use crate::state::State;
use crate::store::{self, Feature};
use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_bug::policy::Policy;
use b42_bug::ports::{CiStatus, CodeHost, PlanWindowHeld, RepoRef};
use b42_store::usage;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

pub const READY: &str = "ready";
pub const SHIPPED: &str = "shipped";
pub const SATISFIED: &str = "satisfied";
pub const WAITING: &str = "waiting";

/// A tick that keeps advancing stops after this many, until the next pass.
const MAX_TICKS_PER_STORY: usize = 8;

/// Does one unit of work for one story (B2's `StoryLane::tick`). A story handed over is `ready`
/// or already `testing`/`building`; the stepper moves it on. Returns [`PlanWindowHeld`] (as an
/// error) when it needed a run and the usage guard refused: the state is then unchanged.
#[async_trait]
pub trait StoryStepper: Send + Sync {
    /// False for a stepper that does nothing: the scheduler then starts no story.
    fn enabled(&self) -> bool {
        true
    }
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome>;
}

/// Does one unit of work of the Accept lane for one `built` feature (G4 B2, `AcceptLane::tick`).
/// Returns [`PlanWindowHeld`] (as an error) when it needed a run and the usage guard refused.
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
}

struct StoryRow {
    id: String,
    after: Vec<String>,
    state: String,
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
        }
    }

    /// Also drive the Accept step of `built` features (G4 B2).
    pub fn with_acceptor(mut self, acceptor: Arc<dyn AcceptStepper>) -> Scheduler {
        self.acceptor = Some(acceptor);
        self
    }

    /// One pass over the features of `repo_id`: the stories of those that are `planned` or
    /// `building`, then the Accept step of those that are `built`.
    pub async fn run_repo(&self, repo_id: i64) -> Result<()> {
        let stories = self.run_stories(repo_id).await;
        let accepts = self.run_accepts(repo_id).await;
        stories.and(accepts)
    }

    /// Tick the Accept lane of every `built` feature of `repo_id` until it stops advancing.
    async fn run_accepts(&self, repo_id: i64) -> Result<()> {
        let Some(acceptor) = &self.acceptor else {
            return Ok(());
        };
        let ids: Vec<i64> = sqlx::query_scalar(
            "select id from features where repo_id = $1 and state = 'built' order by id",
        )
        .bind(repo_id)
        .fetch_all(&self.pool)
        .await?;
        for id in ids {
            for _ in 0..MAX_TICKS_PER_STORY {
                match acceptor.tick(id).await {
                    Ok(Outcome::Advanced) => {}
                    Ok(_) => break,
                    Err(e) if e.downcast_ref::<PlanWindowHeld>().is_some() => {
                        eprintln!("b42d: accept {id}: waits for the plan window");
                        break;
                    }
                    Err(e) => {
                        eprintln!("b42d: accept {id}: {e:#}");
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    async fn run_stories(&self, repo_id: i64) -> Result<()> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "select id from features where repo_id = $1 and state in ('planned', 'building') \
             order by id",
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
        let pass = Pass {
            cap,
            logged: Arc::default(),
        };
        for id in ids {
            if let Err(e) = self.feature(id, &repo, &pass).await {
                eprintln!("b42d: scheduler, feature {id}: {e:#}");
            }
        }
        Ok(())
    }

    async fn stories(&self, feature_id: i64) -> Result<Vec<StoryRow>> {
        let rows: Vec<(String, Vec<String>, String)> = sqlx::query_as(
            "select story_id, after, state from stories where feature_id = $1 order by position",
        )
        .bind(feature_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, after, state)| StoryRow { id, after, state })
            .collect())
    }

    async fn feature(&self, id: i64, repo: &RepoRef, pass: &Pass) -> Result<()> {
        let mut f = store::get(&self.pool, id).await?.context("no feature")?;
        let mut stories = self.stories(id).await?;
        if stories.is_empty() {
            return Ok(());
        }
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

        // waiting -> ready: every `after` story is shipped or satisfied.
        let shipped: HashSet<String> = stories
            .iter()
            .filter(|s| s.state == SHIPPED || s.state == SATISFIED)
            .map(|s| s.id.clone())
            .collect();
        for s in stories.iter_mut().filter(|s| s.state == WAITING) {
            if s.after.iter().all(|a| shipped.contains(a)) {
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

        if stories
            .iter()
            .all(|s| s.state == SHIPPED || s.state == SATISFIED)
        {
            return self.built(&mut f, repo).await;
        }

        // Exceptions first: this tick runs no agent, it takes the owner's answer. A retry puts
        // the story back into a state that is driven (or started, under the cap) below.
        let mut answered = false;
        for s in stories.iter().filter(|s| s.state == "exception") {
            answered |= tick(self.stepper.as_ref(), id, &s.id).await == Some(Outcome::Advanced);
        }
        if answered {
            stories = self.stories(id).await?;
        }

        // Ready stories, to be started while there is a slot and the window is open.
        let mut ready: VecDeque<&str> = VecDeque::new();
        if self.stepper.enabled() {
            ready.extend(
                stories
                    .iter()
                    .filter(|s| s.state == READY)
                    .map(|s| s.id.as_str()),
            );
        }

        // In flight: their CI waits go on whatever the window says; a step that needs a new
        // run waits for a slot and an open window (`Slots`).
        // Each story is driven in its own task, so one story's run does not hold up another's.
        let slots = Arc::new(Slots {
            pool: self.pool.clone(),
            repo_id: repo.id,
            repo: repo.name.clone(),
            feature_id: id,
            window_pu: self.window_pu,
            cap: pass.cap,
            running: Mutex::default(),
            logged: pass.logged.clone(),
        });
        let mut running = JoinSet::new();
        let mut tasks = Vec::new();
        for s in stories.iter().filter(|s| {
            matches!(
                s.state.as_str(),
                "testing" | "building" | "green" | "queued"
            )
        }) {
            let task = running.spawn(drive(self.stepper.clone(), slots.clone(), s.id.clone()));
            tasks.push((task.id(), s.id.clone()));
        }
        loop {
            while let Some(&story) = ready.front() {
                // No `?` in this loop: leaving it early would abort the runs in flight.
                match self.start(&slots, story).await {
                    Ok(true) => {
                        ready.pop_front();
                        let task = running.spawn(drive(
                            self.stepper.clone(),
                            slots.clone(),
                            story.to_owned(),
                        ));
                        tasks.push((task.id(), story.to_owned()));
                    }
                    Ok(false) => break,
                    Err(e) => {
                        eprintln!("b42d: scheduler, feature {id}: {e:#}");
                        ready.clear();
                    }
                }
            }
            let done = match running.join_next_with_id().await {
                Some(Ok((task, ()))) => task,
                Some(Err(e)) => {
                    eprintln!("b42d: scheduler, feature {id}: a story task failed: {e}");
                    e.id()
                }
                None => break,
            };
            if let Some((_, story)) = tasks.iter().find(|(task, _)| *task == done) {
                slots.free(story).await;
            }
        }
        Ok(())
    }

    /// Take a slot for the `ready` story `story_id` and stamp its start (SYS-37).
    async fn start(&self, slots: &Slots, story_id: &str) -> Result<bool> {
        if !slots.take(story_id).await? {
            return Ok(false);
        }
        sqlx::query(
            "update stories set started_at = coalesce(started_at, now()) \
             where feature_id = $1 and story_id = $2",
        )
        .bind(slots.feature_id)
        .bind(story_id)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    /// Every story is shipped or satisfied: `built` once CI on the default branch is green
    /// (SYS-41).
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
            CiStatus::Pending => Ok(()),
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
            "Feature #{n} \"{}\" stopped.\n\n\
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
                &format!("Feature #{n}: {title}"),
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

/// One tick of one story. An error is logged and gives `None`; the story keeps its state (the
/// stepper raises its own exceptions).
async fn tick(stepper: &dyn StoryStepper, feature_id: i64, story_id: &str) -> Option<Outcome> {
    match stepper.tick(feature_id, story_id).await {
        Ok(o) => Some(o),
        Err(e) if e.downcast_ref::<PlanWindowHeld>().is_some() => {
            // SYS-38: not a failure; the next pass asks again.
            eprintln!("b42d: story {feature_id}/{story_id}: waits for the plan window");
            None
        }
        Err(e) => {
            eprintln!("b42d: story {feature_id}/{story_id}: {e:#}");
            None
        }
    }
}

/// Tick one story until it stops advancing, or its next step is a run that has to wait.
async fn drive(stepper: Arc<dyn StoryStepper>, slots: Arc<Slots>, story_id: String) {
    let feature_id = slots.feature_id;
    for _ in 0..MAX_TICKS_PER_STORY {
        let go = match slots.runs_next(&story_id).await {
            Ok(true) => slots.take(&story_id).await,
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
        if tick(stepper.as_ref(), feature_id, &story_id).await != Some(Outcome::Advanced) {
            break;
        }
    }
}

struct Pass {
    cap: usize,
    /// The held window is logged once per pass.
    logged: Arc<AtomicBool>,
}

/// The cap and the plan window, asked before each step that starts a run. The features of a
/// repository are driven one after the other, so the runs going on are all of one feature.
struct Slots {
    pool: PgPool,
    repo_id: i64,
    repo: String,
    feature_id: i64,
    window_pu: f64,
    cap: usize,
    /// The stories with a slot taken in this pass, until their task ends.
    running: Mutex<HashSet<String>>,
    logged: Arc<AtomicBool>,
}

impl Slots {
    /// True when the next tick of the story starts a run: Test, Build or Resolve.
    async fn runs_next(&self, story_id: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "select state = 'ready' \
             or (state = 'building' and green_sha is null) \
             or (state = 'queued' and queue_entry_id is null and input is not null) \
             from stories where feature_id = $1 and story_id = $2",
        )
        .bind(self.feature_id)
        .bind(story_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Whether a run of the story may start now (SYS-37, SYS-38); takes its slot if so.
    async fn take(&self, story_id: &str) -> Result<bool> {
        // Held over the reads, so two tasks cannot take the last slot.
        let mut running = self.running.lock().await;
        if usage::plan_window(&self.pool, self.window_pu).await?.held() {
            if !self.logged.swap(true, Ordering::Relaxed) {
                eprintln!(
                    "b42d: repo {}: plan window held, no story run starts (SYS-38)",
                    self.repo
                );
            }
            return Ok(false);
        }
        if running.contains(story_id) {
            return Ok(true);
        }
        let ids: Vec<&str> = running.iter().map(String::as_str).collect();
        // A `building` story has its slot by its state; only the runs going on limit it (an
        // owner's `retry` can leave more stories in these states than the cap).
        let others: i64 = sqlx::query_scalar(
            "select count(*) from stories s join features f on f.id = s.feature_id \
             where f.repo_id = $1 and s.state in ('testing', 'building') \
             and not (s.feature_id = $2 and s.story_id = any($3)) \
             and not exists (select 1 from stories me where me.feature_id = $2 \
             and me.story_id = $4 and me.state = 'building')",
        )
        .bind(self.repo_id)
        .bind(self.feature_id)
        .bind(&ids)
        .bind(story_id)
        .fetch_one(&self.pool)
        .await?;
        if others as usize + ids.len() >= self.cap {
            return Ok(false);
        }
        running.insert(story_id.to_owned());
        Ok(true)
    }

    async fn free(&self, story_id: &str) {
        self.running.lock().await.remove(story_id);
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
