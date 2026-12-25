//! The feature loop of the daemon (SYS-17 to SYS-20): one lane run per
//! repository in its own task, like the bug loop, so a long Shape step blocks
//! neither the queue nor another repository.

use crate::daemon::with_lane_lock;
use anyhow::Result;
use b42_feature::accept::AcceptLane;
use b42_feature::monitor::Monitor;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::story::StoryLane;
use b42_feature::{FeatureLane, Outcome};
use sqlx::PgPool;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

/// A tick that keeps advancing stops after this many, until the next pass.
const MAX_TICKS_PER_FEATURE: usize = 8;

#[derive(Clone)]
pub struct FeatureLoop {
    pool: PgPool,
    lane: Arc<FeatureLane>,
    sched: Arc<Scheduler>,
    code: Arc<dyn b42_bug::ports::CodeHost>,
    in_flight: Arc<Mutex<HashSet<i64>>>,
    /// The repositories whose scheduler pass is running.
    scheduling: Arc<Mutex<HashSet<i64>>>,
}

struct Flight {
    set: Arc<Mutex<HashSet<i64>>>,
    repo: i64,
}

impl Flight {
    /// `None` when `repo` is in `set` already.
    fn take(set: &Arc<Mutex<HashSet<i64>>>, repo: i64) -> Option<Flight> {
        set.lock().unwrap().insert(repo).then(|| Flight {
            set: set.clone(),
            repo,
        })
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.set.lock().unwrap().remove(&self.repo);
    }
}

impl FeatureLoop {
    /// The story stepper is B2's story lane, on the same code host, runner and Inbox as the
    /// feature lane.
    pub fn new(pool: PgPool, lane: FeatureLane) -> FeatureLoop {
        let stepper = Arc::new(StoryLane::new(pool.clone(), lane.ports().story_ports()));
        FeatureLoop::with_stepper(pool, lane, stepper)
    }

    pub fn with_stepper(
        pool: PgPool,
        lane: FeatureLane,
        stepper: Arc<dyn StoryStepper>,
    ) -> FeatureLoop {
        let window_pu = b42_store::usage::window_pu_from_env().unwrap_or_else(|e| {
            eprintln!("b42d: {e:#}; using the default plan window");
            b42_store::usage::DEFAULT_WINDOW_PU
        });
        let ports = lane.ports();
        let code = ports.code.clone();
        let sched = Scheduler::new(
            pool.clone(),
            ports.code.clone(),
            ports.inbox.clone(),
            stepper,
            window_pu,
        )
        .with_acceptor(Arc::new(AcceptLane::new(
            pool.clone(),
            ports.story_ports(),
            ports.forge.clone(),
        )));
        FeatureLoop {
            pool,
            lane: Arc::new(lane),
            sched: Arc::new(sched),
            code,
            in_flight: Arc::default(),
            scheduling: Arc::default(),
        }
    }

    /// The milestone pass (G4 B4, SYS-52): close and reopen milestones. Returns the changes made.
    pub async fn milestones_pass(&self) -> Result<Vec<(i64, b42_feature::milestone::Change)>> {
        b42_feature::milestone::pass(&self.pool, self.code.as_ref()).await
    }

    /// Per registered repository, start a feature lane run and a scheduler pass, each unless
    /// one is still running; does not wait for them. Returns the started tasks. The two are
    /// apart, so a long lane step (Shape, Design, Cut) does not hold up the stories, and the
    /// scheduler's own runs outlive its pass.
    pub async fn pass(&self) -> Result<Vec<JoinHandle<()>>> {
        let repos: Vec<i64> = sqlx::query_scalar("select id from repos order by id")
            .fetch_all(&self.pool)
            .await?;
        let mut started = Vec::new();
        for repo in repos {
            if let Some(flight) = Flight::take(&self.in_flight, repo) {
                let (pool, lane) = (self.pool.clone(), self.lane.clone());
                started.push(tokio::spawn(async move {
                    let _flight = flight;
                    if let Err(e) = run_lane(&pool, &lane, repo).await {
                        eprintln!("b42d: features of repo {repo}: {e:#}");
                    }
                }));
            }
            if let Some(flight) = Flight::take(&self.scheduling, repo) {
                let sched = self.sched.clone();
                started.push(tokio::spawn(async move {
                    let _flight = flight;
                    if let Err(e) = sched.run_repo(repo).await {
                        eprintln!("b42d: scheduler, repo {repo}: {e:#}");
                    }
                }));
            }
        }
        Ok(started)
    }
}

/// The monitor pass (G4 B5, SYS-53, SYS-54) over every registered repository, one at a time.
/// Returns the status lines that changed. One repository's error does not stop the others.
pub async fn monitor_pass(pool: &PgPool, monitor: &Monitor) -> Result<Vec<String>> {
    let repos: Vec<i64> = sqlx::query_scalar("select id from repos order by id")
        .fetch_all(pool)
        .await?;
    let mut lines = Vec::new();
    for repo in repos {
        let pass = with_lane_lock(pool, "monitor", repo, async {
            lines.extend(monitor.repo_pass(repo).await?);
            Ok(())
        });
        if let Err(e) = pass.await {
            eprintln!("b42d: monitor, repo {repo}: {e:#}");
        }
    }
    Ok(lines)
}

/// Tick every feature of `repo` that has work or waits for an answer.
/// Without work when another process holds the repository's feature lane.
pub async fn run_lane(pool: &PgPool, lane: &FeatureLane, repo: i64) -> Result<()> {
    with_lane_lock(pool, "feature", repo, lane_locked(pool, lane, repo)).await
}

async fn lane_locked(pool: &PgPool, lane: &FeatureLane, repo: i64) -> Result<()> {
    // Every state that has work or waits for an answer; `planned` and `building` belong to
    // the scheduler, `built` and `dropped` are final.
    let ids: Vec<i64> = sqlx::query_scalar(
        "select id from features where repo_id = $1 \
         and state in ('idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok', 'exception') order by id",
    )
    .bind(repo)
    .fetch_all(pool)
    .await?;
    for id in ids {
        for _ in 0..MAX_TICKS_PER_FEATURE {
            match lane.tick(id).await {
                Ok(Outcome::Advanced) => {}
                Ok(_) => break,
                Err(e) if e.downcast_ref::<b42_bug::ports::PlanWindowHeld>().is_some() => {
                    // SYS-38: the state is unchanged; the next pass asks again.
                    eprintln!("b42d: feature {id}: run waits for the plan window: {e:#}");
                    break;
                }
                Err(e) => {
                    eprintln!("b42d: feature {id}: {e:#}");
                    break;
                }
            }
        }
    }
    Ok(())
}
