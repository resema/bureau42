//! The bug loop of the daemon (SYS-1, SYS-14): one lane runner per
//! repository, each in its own task, so a long agent step blocks neither the
//! queue loop nor another repository. While a step runs, each further pass
//! wakes the runner to record new issues and move its other bugs on.

use anyhow::Result;
use b42_bug::{Lane, Outcome};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;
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
    /// The repositories with a lane run, each with the signal that wakes it.
    in_flight: Arc<Mutex<HashMap<i64, Arc<Notify>>>>,
}

/// Takes the repository out of `in_flight` when the task ends, however.
struct Flight {
    runs: Arc<Mutex<HashMap<i64, Arc<Notify>>>>,
    repo: i64,
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.runs.lock().unwrap().remove(&self.repo);
    }
}

/// The bugs of one lane run that are being ticked. `tick` saves the whole bug
/// row, so only the holder of a bug's claim may tick it.
type Claims = Mutex<HashSet<i64>>;

struct Claim<'a> {
    claims: &'a Claims,
    id: i64,
}

impl<'a> Claim<'a> {
    fn take(claims: &'a Claims, id: i64) -> Option<Claim<'a>> {
        claims
            .lock()
            .unwrap()
            .insert(id)
            .then(|| Claim { claims, id })
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.claims.lock().unwrap().remove(&self.id);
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
    /// running, and wake those that have one; does not wait for them. Returns
    /// the started tasks.
    pub async fn pass(&self) -> Result<Vec<JoinHandle<()>>> {
        let repos: Vec<i64> = sqlx::query_scalar("select id from repos order by id")
            .fetch_all(&self.pool)
            .await?;
        let mut started = Vec::new();
        for repo in repos {
            let wake = {
                let mut runs = self.in_flight.lock().unwrap();
                if let Some(wake) = runs.get(&repo) {
                    wake.notify_one();
                    continue;
                }
                let wake = Arc::new(Notify::new());
                runs.insert(repo, wake.clone());
                wake
            };
            let flight = Flight {
                runs: self.in_flight.clone(),
                repo,
            };
            let (pool, lane) = (self.pool.clone(), self.lane.clone());
            started.push(tokio::spawn(async move {
                let _flight = flight;
                if let Err(e) = run_woken_lane(&pool, &lane, repo, &wake).await {
                    eprintln!("b42d: bugs of repo {repo}: {e:#}");
                }
            }));
        }
        Ok(started)
    }

    /// Whether a lane run of `repo` is going on in this process.
    pub fn is_running(&self, repo: i64) -> bool {
        self.in_flight.lock().unwrap().contains_key(&repo)
    }
}

/// Intake, then tick every bug that is not done or dropped. Returns without
/// work when another process holds the repository's lane.
pub async fn run_lane(pool: &PgPool, lane: &Lane, repo: i64) -> Result<()> {
    run_woken_lane(pool, lane, repo, &Notify::new()).await
}

/// `run_lane` that also polls the other bugs each time `wake` is signalled.
async fn run_woken_lane(pool: &PgPool, lane: &Lane, repo: i64, wake: &Notify) -> Result<()> {
    with_lane_lock(pool, "bug", repo, lane_locked(pool, lane, repo, wake)).await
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

/// The main sweep runs the agent steps, one at a time. Beside it, each wake
/// polls the bugs whose next tick runs no step. Both are one task, and neither
/// is dropped in the middle of a tick.
async fn lane_locked(pool: &PgPool, lane: &Lane, repo: i64, wake: &Notify) -> Result<()> {
    let claims = Claims::default();
    let done = Notify::new();
    let sweep = async {
        let result = sweep(pool, lane, repo, &claims).await;
        done.notify_one();
        result
    };
    let polls = async {
        loop {
            tokio::select! {
                biased;
                _ = done.notified() => break,
                _ = wake.notified() => {}
            }
            if let Err(e) = poll(pool, lane, repo, &claims).await {
                eprintln!("b42d: bugs of repo {repo}: {e:#}");
            }
        }
    };
    let (result, ()) = tokio::join!(sweep, polls);
    result
}

/// Intake, then tick every open bug, agent steps included.
async fn sweep(pool: &PgPool, lane: &Lane, repo: i64, claims: &Claims) -> Result<()> {
    lane.intake(repo).await?;
    for id in open_bugs(pool, repo).await? {
        let Some(_claim) = Claim::take(claims, id) else {
            continue;
        };
        for _ in 0..MAX_TICKS_PER_BUG {
            if !tick(lane, id).await {
                break;
            }
        }
    }
    Ok(())
}

/// Intake, then tick the unclaimed bugs up to where an agent step comes next.
async fn poll(pool: &PgPool, lane: &Lane, repo: i64, claims: &Claims) -> Result<()> {
    if let Err(e) = lane.intake(repo).await {
        eprintln!("b42d: intake of repo {repo}: {e:#}");
    }
    for id in open_bugs(pool, repo).await? {
        let Some(_claim) = Claim::take(claims, id) else {
            continue;
        };
        for _ in 0..MAX_TICKS_PER_BUG {
            // Read under the claim: these two states run an agent step.
            let step_next: bool =
                sqlx::query_scalar("select state in ('recorded', 'red') from bugs where id = $1")
                    .bind(id)
                    .fetch_one(pool)
                    .await?;
            if step_next || !tick(lane, id).await {
                break;
            }
        }
    }
    Ok(())
}

async fn open_bugs(pool: &PgPool, repo: i64) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "select id from bugs where repo_id = $1 and state <> 'done'
         and not (state = 'exception' and (detail = 'dropped'
             or (resume_state is null and detail like 'dropped: %'))) order by id",
    )
    .bind(repo)
    .fetch_all(pool)
    .await?)
}

/// One tick; whether the bug advanced, so that it can be ticked again.
async fn tick(lane: &Lane, id: i64) -> bool {
    match lane.tick(id).await {
        Ok(outcome) => outcome == Outcome::Advanced,
        Err(e) if e.downcast_ref::<b42_bug::ports::PlanWindowHeld>().is_some() => {
            // SYS-38: the state is unchanged; the next pass asks again.
            eprintln!("b42d: bug {id}: run waits for the plan window: {e:#}");
            false
        }
        Err(e) => {
            eprintln!("b42d: bug {id}: {e:#}");
            false
        }
    }
}
