//! The bug loop of the daemon (SYS-1, SYS-14): one lane runner per
//! repository, each in its own task, so a long agent step blocks neither the
//! queue loop nor another repository.

use anyhow::Result;
use b42_bug::{Lane, Outcome};
use sqlx::PgPool;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

/// Advisory lock of a repository's lane. The namespaces (`:bug`, `:feature`)
/// differ from each other and from the merge queue's (`:queue`).
fn lock_key(ns: &str) -> String {
    format!("hashtext(current_schema() || ':{ns}'), $1")
}

/// A tick that keeps advancing stops after this many, until the next pass.
const MAX_TICKS_PER_BUG: usize = 8;

#[derive(Clone)]
pub struct BugLoop {
    pool: PgPool,
    lane: Arc<Lane>,
    in_flight: Arc<Mutex<HashSet<i64>>>,
}

/// Takes the repository out of `in_flight` when the task ends, however.
struct Flight {
    set: Arc<Mutex<HashSet<i64>>>,
    repo: i64,
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.set.lock().unwrap().remove(&self.repo);
    }
}

impl BugLoop {
    pub fn new(pool: PgPool, lane: Lane) -> BugLoop {
        BugLoop {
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
                    eprintln!("b42d: bugs of repo {repo}: {e:#}");
                }
            }));
        }
        Ok(started)
    }

    /// Whether a lane run of `repo` is going on in this process.
    pub fn is_running(&self, repo: i64) -> bool {
        self.in_flight.lock().unwrap().contains(&repo)
    }
}

/// Intake, then tick every bug that is not done or dropped. Returns without
/// work when another process holds the repository's lane.
pub async fn run_lane(pool: &PgPool, lane: &Lane, repo: i64) -> Result<()> {
    with_lane_lock(pool, "bug", repo, lane_locked(pool, lane, repo)).await
}

/// Run `work` while holding the lane lock `ns` of `repo`; returns without
/// work when another process holds it.
pub async fn with_lane_lock(
    pool: &PgPool,
    ns: &str,
    repo: i64,
    work: impl std::future::Future<Output = Result<()>>,
) -> Result<()> {
    let key = lock_key(ns);
    let mut lock = pool.acquire().await?;
    let got: bool = sqlx::query_scalar(&format!("select pg_try_advisory_lock({key})"))
        .bind(repo as i32)
        .fetch_one(&mut *lock)
        .await?;
    if !got {
        return Ok(());
    }
    let result = work.await;
    let unlocked = sqlx::query_scalar::<_, bool>(&format!("select pg_advisory_unlock({key})"))
        .bind(repo as i32)
        .fetch_one(&mut *lock)
        .await;
    if !matches!(unlocked, Ok(true)) {
        // Do not hand a connection that may still hold the lock back to the pool.
        drop(lock.detach());
    }
    result
}

async fn lane_locked(pool: &PgPool, lane: &Lane, repo: i64) -> Result<()> {
    lane.intake(repo).await?;
    let ids: Vec<i64> = sqlx::query_scalar(
        "select id from bugs where repo_id = $1 and state <> 'done'
         and not (state = 'exception' and detail = 'dropped') order by id",
    )
    .bind(repo)
    .fetch_all(pool)
    .await?;
    for id in ids {
        for _ in 0..MAX_TICKS_PER_BUG {
            match lane.tick(id).await {
                Ok(Outcome::Advanced) => {}
                Ok(_) => break,
                Err(e) if e.downcast_ref::<b42_bug::ports::PlanWindowHeld>().is_some() => {
                    // SYS-38: the state is unchanged; the next pass asks again.
                    eprintln!("b42d: bug {id}: run waits for the plan window: {e:#}");
                    break;
                }
                Err(e) => {
                    eprintln!("b42d: bug {id}: {e:#}");
                    break;
                }
            }
        }
    }
    Ok(())
}
