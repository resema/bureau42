//! The feature loop of the daemon (SYS-17 to SYS-20): one lane run per
//! repository in its own task, like the bug loop, so a long Shape step blocks
//! neither the queue nor another repository.

use crate::daemon::with_lane_lock;
use anyhow::Result;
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
    in_flight: Arc<Mutex<HashSet<i64>>>,
}

struct Flight {
    set: Arc<Mutex<HashSet<i64>>>,
    repo: i64,
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.set.lock().unwrap().remove(&self.repo);
    }
}

impl FeatureLoop {
    pub fn new(pool: PgPool, lane: FeatureLane) -> FeatureLoop {
        FeatureLoop {
            pool,
            lane: Arc::new(lane),
            in_flight: Arc::default(),
        }
    }

    /// Start a lane run for every registered repository that has none
    /// running; does not wait for them. Returns the started tasks.
    pub async fn pass(&self) -> Result<Vec<JoinHandle<()>>> {
        let repos: Vec<i64> = sqlx::query_scalar("select id from repos order by id")
            .fetch_all(&self.pool)
            .await?;
        let mut started = Vec::new();
        for repo in repos {
            if !self.in_flight.lock().unwrap().insert(repo) {
                continue;
            }
            let flight = Flight {
                set: self.in_flight.clone(),
                repo,
            };
            let (pool, lane) = (self.pool.clone(), self.lane.clone());
            started.push(tokio::spawn(async move {
                let _flight = flight;
                if let Err(e) = run_lane(&pool, &lane, repo).await {
                    eprintln!("b42d: features of repo {repo}: {e:#}");
                }
            }));
        }
        Ok(started)
    }
}

/// Tick every feature of `repo` that has work or waits for an answer.
/// Without work when another process holds the repository's feature lane.
pub async fn run_lane(pool: &PgPool, lane: &FeatureLane, repo: i64) -> Result<()> {
    with_lane_lock(pool, "feature", repo, lane_locked(pool, lane, repo)).await
}

async fn lane_locked(pool: &PgPool, lane: &FeatureLane, repo: i64) -> Result<()> {
    // Every state that has work or waits for an answer; `planned` and `dropped`
    // are final.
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
