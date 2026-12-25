//! The slice scheduler of G3 (SYS-37, SYS-38, SYS-41). Plain daemon code, no LLM (RC4).
//!
//! Per repository and daemon pass, for each feature in `planned` or `building`:
//! - a `planned` feature with slices becomes `building`;
//! - a `waiting` slice becomes `ready` when every `after` slice is `shipped` or `satisfied`
//!   (ASSUMPTION, owner's decision 24 Dec: `satisfied` is a slice whose behaviour was already on
//!   the default branch; it has no pull request);
//! - an `exception` slice is ticked once first, which takes the owner's answer;
//! - slices in `testing`, `building`, `green` or `queued` are ticked on (their runs and CI
//!   waits), all of a feature's at once;
//! - `ready` slices are started alongside them, oldest first, while fewer than the cap
//!   (`slice_cap` in `bureau42.toml`, default 3, ASSUMPTION) are `testing`, `building` or just
//!   started in the repository, and not while the plan window is held (SYS-38; nothing changes,
//!   the next pass asks again). A slice that leaves those states frees its place in the same
//!   pass;
//! - when every slice is `shipped` or `satisfied` and CI on the default branch is green, the feature is
//!   `built` (SYS-41).
//!
//! A slice in `exception` or `dropped` is neither, so only its dependants wait (design
//! section 2); a `dropped` slice also keeps the feature from `built` (ASSUMPTION: the Inbox
//! item that would let the owner mark it built anyway is an open point, not built). A cycle or an unknown `after` id raises a feature exception: Cut checks
//! it, this is the defensive second check.
//!
//! "Run this slice's steps" is the [`SliceStepper`] port (B2's `SliceLane`). The scheduler
//! never writes a state past `ready`; the stepper moves a slice on (B3: `green` to `queued`
//! and `shipped`), and the scheduler ticks `green`, `queued` and `exception` slices too.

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
use tokio::task::JoinSet;

pub const READY: &str = "ready";
pub const SHIPPED: &str = "shipped";
pub const SATISFIED: &str = "satisfied";
pub const WAITING: &str = "waiting";

/// A tick that keeps advancing stops after this many, until the next pass.
const MAX_TICKS_PER_SLICE: usize = 8;

/// Does one unit of work for one slice (B2's `SliceLane::tick`). A slice handed over is `ready`
/// or already `testing`/`building`; the stepper moves it on. Returns [`PlanWindowHeld`] (as an
/// error) when it needed a run and the usage guard refused: the state is then unchanged.
#[async_trait]
pub trait SliceStepper: Send + Sync {
    /// False for a stepper that does nothing: the scheduler then starts no slice.
    fn enabled(&self) -> bool {
        true
    }
    async fn tick(&self, feature_id: i64, slice_id: &str) -> Result<Outcome>;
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
    stepper: Arc<dyn SliceStepper>,
    /// The Accept lane, when the daemon runs one (G4 B2).
    acceptor: Option<Arc<dyn AcceptStepper>>,
    window_pu: f64,
}

struct SliceRow {
    id: String,
    after: Vec<String>,
    state: String,
}

impl Scheduler {
    pub fn new(
        pool: PgPool,
        code: Arc<dyn CodeHost>,
        inbox: Arc<dyn FeatureInbox>,
        stepper: Arc<dyn SliceStepper>,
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

    /// One pass over the features of `repo_id`: the slices of those that are `planned` or
    /// `building`, then the Accept step of those that are `built`.
    pub async fn run_repo(&self, repo_id: i64) -> Result<()> {
        let slices = self.run_slices(repo_id).await;
        let accepts = self.run_accepts(repo_id).await;
        slices.and(accepts)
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
            for _ in 0..MAX_TICKS_PER_SLICE {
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

    async fn run_slices(&self, repo_id: i64) -> Result<()> {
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
        let cap = Policy::from_toml(toml.as_deref())?.slice_cap;
        let window = usage::plan_window(&self.pool, self.window_pu).await?;
        let mut pass = Pass {
            cap,
            held: window.held(),
            logged: false,
        };
        for id in ids {
            if let Err(e) = self.feature(id, &repo, &mut pass).await {
                eprintln!("b42d: scheduler, feature {id}: {e:#}");
            }
        }
        Ok(())
    }

    async fn slices(&self, feature_id: i64) -> Result<Vec<SliceRow>> {
        let rows: Vec<(String, Vec<String>, String)> = sqlx::query_as(
            "select slice_id, after, state from slices where feature_id = $1 order by position",
        )
        .bind(feature_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, after, state)| SliceRow { id, after, state })
            .collect())
    }

    async fn feature(&self, id: i64, repo: &RepoRef, pass: &mut Pass) -> Result<()> {
        let mut f = store::get(&self.pool, id).await?.context("no feature")?;
        let mut slices = self.slices(id).await?;
        if slices.is_empty() {
            return Ok(());
        }
        if f.state()? == State::Planned {
            f.transition(State::Building)?;
            store::save(&self.pool, &f).await?;
        }
        if let Err(m) = check_dag(&slices) {
            return self
                .raise(
                    &mut f,
                    "the slice schedule",
                    "The slice plan cannot be scheduled",
                    m,
                )
                .await;
        }

        // waiting -> ready: every `after` slice is shipped or satisfied.
        let shipped: HashSet<String> = slices
            .iter()
            .filter(|s| s.state == SHIPPED || s.state == SATISFIED)
            .map(|s| s.id.clone())
            .collect();
        for s in slices.iter_mut().filter(|s| s.state == WAITING) {
            if s.after.iter().all(|a| shipped.contains(a)) {
                sqlx::query("update slices set state = $3 where feature_id = $1 and slice_id = $2")
                    .bind(id)
                    .bind(&s.id)
                    .bind(READY)
                    .execute(&self.pool)
                    .await?;
                s.state = READY.into();
            }
        }

        if slices
            .iter()
            .all(|s| s.state == SHIPPED || s.state == SATISFIED)
        {
            return self.built(&mut f, repo).await;
        }

        // Exceptions first: this tick runs no agent, it takes the owner's answer. A retry puts
        // the slice back into a state that is driven (or started, under the cap) below.
        let mut answered = false;
        for s in slices.iter().filter(|s| s.state == "exception") {
            answered |= tick(self.stepper.as_ref(), id, &s.id).await == Some(Outcome::Advanced);
        }
        if answered {
            slices = self.slices(id).await?;
        }

        // Start ready slices while the window is open.
        let mut ready: VecDeque<&str> = VecDeque::new();
        if self.stepper.enabled() {
            ready.extend(
                slices
                    .iter()
                    .filter(|s| s.state == READY)
                    .map(|s| s.id.as_str()),
            );
        }
        if pass.held && !ready.is_empty() {
            ready.clear();
            if !pass.logged {
                pass.logged = true;
                eprintln!(
                    "b42d: repo {}: plan window held, no slice starts this pass (SYS-38)",
                    repo.name
                );
            }
        }

        // In flight: their runs and waits go on whatever the window says; a step that needs a
        // new run is refused by the runner's guard (PlanWindowHeld) and tried again next pass.
        // Each slice is driven in its own task, so one slice's run does not hold up another's.
        let mut running = JoinSet::new();
        for s in slices.iter().filter(|s| {
            matches!(
                s.state.as_str(),
                "testing" | "building" | "green" | "queued"
            )
        }) {
            running.spawn(drive(self.stepper.clone(), id, s.id.clone()));
        }
        // Slices started here still read `ready` while their first run goes on, so the cap
        // counts them by this list (task, slice), not by their state.
        let mut starting = Vec::new();
        loop {
            while let Some(&slice) = ready.front() {
                // No `?` in this loop: leaving it early would abort the runs in flight.
                match self.start(repo.id, id, slice, &starting, pass.cap).await {
                    Ok(true) => {
                        ready.pop_front();
                        let task = running.spawn(drive(self.stepper.clone(), id, slice.to_owned()));
                        starting.push((task.id(), slice.to_owned()));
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
                    eprintln!("b42d: scheduler, feature {id}: a slice task failed: {e}");
                    e.id()
                }
                None => break,
            };
            starting.retain(|(task, _)| *task != done);
        }
        Ok(())
    }

    /// Mark `slice_id` as started if the cap has room for it (SYS-37). `starting` are the slices
    /// of this feature already started and still driven.
    async fn start(
        &self,
        repo_id: i64,
        feature_id: i64,
        slice_id: &str,
        starting: &[(tokio::task::Id, String)],
        cap: usize,
    ) -> Result<bool> {
        let ids: Vec<&str> = starting.iter().map(|(_, s)| s.as_str()).collect();
        let others: i64 = sqlx::query_scalar(
            "select count(*) from slices s join features f on f.id = s.feature_id \
             where f.repo_id = $1 and s.state in ('testing', 'building') \
             and not (s.feature_id = $2 and s.slice_id = any($3))",
        )
        .bind(repo_id)
        .bind(feature_id)
        .bind(&ids)
        .fetch_one(&self.pool)
        .await?;
        if others as usize + ids.len() >= cap {
            return Ok(false);
        }
        sqlx::query(
            "update slices set started_at = coalesce(started_at, now()) \
             where feature_id = $1 and slice_id = $2",
        )
        .bind(feature_id)
        .bind(slice_id)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    /// Every slice is shipped or satisfied: `built` once CI on the default branch is green
    /// (SYS-41).
    async fn built(&self, f: &mut Feature, repo: &RepoRef) -> Result<()> {
        // ASSUMPTION: "main" is judged at the merge commit of the slice shipped last. When no
        // slice shipped (all satisfied) there is no merge commit: ASSUMPTION, main is judged at
        // its current head (the branch name stands for the commit when asking the forge).
        let pr: Option<i32> = sqlx::query_scalar(
            "select pr_number from slices where feature_id = $1 and pr_number is not null \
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
                    "select exists(select 1 from slices where feature_id = $1 \
                     and state = 'shipped')",
                )
                .bind(f.id)
                .fetch_one(&self.pool)
                .await?;
                if any_shipped {
                    eprintln!(
                        "b42d: feature {}: shipped slices have no pull request number",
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
            // ASSUMPTION: a red `main` after the last slice shipped is an exception for the
            // owner (Resolve is B3's, for slice PRs only).
            other => {
                let text = format!(
                    "CI on {} at {sha} is not green: {other:?}",
                    repo.default_branch
                );
                self.raise(
                    f,
                    "the check of main",
                    "CI on main is red after the last slice",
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
             - {RETRY}: schedule the slices again\n\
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

/// One tick of one slice. An error is logged and gives `None`; the slice keeps its state (the
/// stepper raises its own exceptions).
async fn tick(stepper: &dyn SliceStepper, feature_id: i64, slice_id: &str) -> Option<Outcome> {
    match stepper.tick(feature_id, slice_id).await {
        Ok(o) => Some(o),
        Err(e) if e.downcast_ref::<PlanWindowHeld>().is_some() => {
            // SYS-38: not a failure; the next pass asks again.
            eprintln!("b42d: slice {feature_id}/{slice_id}: waits for the plan window");
            None
        }
        Err(e) => {
            eprintln!("b42d: slice {feature_id}/{slice_id}: {e:#}");
            None
        }
    }
}

/// Tick one slice until it stops advancing.
async fn drive(stepper: Arc<dyn SliceStepper>, feature_id: i64, slice_id: String) {
    for _ in 0..MAX_TICKS_PER_SLICE {
        if tick(stepper.as_ref(), feature_id, &slice_id).await != Some(Outcome::Advanced) {
            break;
        }
    }
}

struct Pass {
    cap: usize,
    held: bool,
    logged: bool,
}

/// Unknown `after` ids and cycles (Kahn's algorithm); `Err` has the reason.
fn check_dag(slices: &[SliceRow]) -> std::result::Result<(), String> {
    let ids: HashSet<&str> = slices.iter().map(|s| s.id.as_str()).collect();
    for s in slices {
        for a in &s.after {
            if !ids.contains(a.as_str()) {
                return Err(format!("slice {:?} comes after unknown slice {a:?}", s.id));
            }
        }
    }
    let mut left: HashMap<&str, usize> = slices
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
        for s in slices.iter().filter(|s| s.after.iter().any(|a| a == id)) {
            let n = left.get_mut(s.id.as_str()).unwrap();
            *n -= 1;
            if *n == 0 {
                queue.push(s.id.as_str());
            }
        }
    }
    if done == slices.len() {
        Ok(())
    } else {
        let mut stuck: Vec<&str> = left
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(k, _)| *k)
            .collect();
        stuck.sort();
        Err(format!(
            "the slices {stuck:?} depend on each other in a cycle"
        ))
    }
}
