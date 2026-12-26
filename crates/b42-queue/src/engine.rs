//! The queue runner: one per repository, oldest entry first.

use crate::cmd::ExitError;
use crate::forge::*;
use anyhow::Result;
use sqlx::PgPool;
use std::time::Duration;
use tokio::time::{Instant, sleep};

/// Advisory lock per repository: the first key is a hash of the schema (so
/// two databases or test schemas on one server do not share locks), the second
/// is the repo id.
const LOCK_KEY: &str = "hashtext(current_schema() || ':queue'), $1";

#[derive(Debug, Clone)]
pub struct RunOpts {
    /// Pause between two looks at the checks.
    pub poll: Duration,
    /// Give up on pending checks after this long.
    pub timeout: Duration,
}

impl Default for RunOpts {
    fn default() -> Self {
        RunOpts {
            poll: Duration::from_secs(15),
            timeout: Duration::from_secs(30 * 60),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    pub merged: u32,
    pub failed: u32,
}

enum Outcome {
    Merged(String),
    Failed(String),
}

/// Process the queue of repo `name` until it is empty (SYS-6). Errors with an
/// `ExitError` of code 5 when another run holds the repository.
pub async fn run_repo<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    name: &str,
    opts: &RunOpts,
) -> Result<RunReport> {
    let repo: Option<(i64, String)> =
        sqlx::query_as("select id, github from repos where name = $1")
            .bind(name)
            .fetch_optional(pool)
            .await?;
    let Some((repo_id, github)) = repo else {
        return Err(ExitError::new(2, format!("no repository named {name}")).into());
    };

    let mut lock = pool.acquire().await?;
    let got: bool = sqlx::query_scalar(&format!("select pg_try_advisory_lock({LOCK_KEY})"))
        .bind(repo_id as i32)
        .fetch_one(&mut *lock)
        .await?;
    if !got {
        return Err(ExitError::new(5, format!("a run is already running for {name}")).into());
    }
    let result = run_locked(pool, forge, repo_id, &github, opts).await;
    let unlocked = sqlx::query_scalar::<_, bool>(&format!("select pg_advisory_unlock({LOCK_KEY})"))
        .bind(repo_id as i32)
        .fetch_one(&mut *lock)
        .await;
    if !matches!(unlocked, Ok(true)) {
        // Do not hand a connection that may still hold the lock back to the pool.
        drop(lock.detach());
    }
    result
}

async fn run_locked<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    repo_id: i64,
    github: &str,
    opts: &RunOpts,
) -> Result<RunReport> {
    recover(pool, forge, repo_id, github).await?;
    let mut report = RunReport::default();
    loop {
        let next: Option<(i64, i32)> = sqlx::query_as(
            "select id, pr_number from queue_entries
             where repo_id = $1 and state = 'queued' order by id limit 1",
        )
        .bind(repo_id)
        .fetch_optional(pool)
        .await?;
        let Some((id, pr)) = next else {
            return Ok(report);
        };
        if !claim(pool, id).await? {
            return Ok(report);
        }
        match process(pool, forge, github, id, pr, opts).await? {
            Outcome::Merged(sha) => {
                sqlx::query(
                    "update queue_entries set state = 'merged', merged_sha = $2,
                     detail = '', updated_at = now() where id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(pool)
                .await?;
                report.merged += 1;
            }
            Outcome::Failed(detail) => {
                set_state(pool, id, "failed", &detail).await?;
                report.failed += 1;
            }
        }
    }
}

async fn set_state(pool: &PgPool, id: i64, state: &str, detail: &str) -> Result<()> {
    sqlx::query(
        "update queue_entries set state = $2, detail = $3, updated_at = now() where id = $1",
    )
    .bind(id)
    .bind(state)
    .bind(detail)
    .execute(pool)
    .await?;
    Ok(())
}

/// Put the entry in flight; false while a deploy holds new merges (SYS-64).
async fn claim(pool: &PgPool, id: i64) -> Result<bool> {
    let mut tx = pool.begin().await?;
    b42_store::hold::lock(&mut tx).await?;
    if b42_store::hold::held(&mut *tx).await?.is_some() {
        return Ok(false);
    }
    sqlx::query("update queue_entries set state = 'updating', updated_at = now() where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// SYS-14: an entry left in flight is merged if GitHub says so, else requeued.
async fn recover<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    repo_id: i64,
    github: &str,
) -> Result<()> {
    let stuck: Vec<(i64, i32)> = sqlx::query_as(
        "select id, pr_number from queue_entries
         where repo_id = $1 and state in ('updating', 'checking') order by id",
    )
    .bind(repo_id)
    .fetch_all(pool)
    .await?;
    for (id, pr) in stuck {
        match forge.pr(github, pr).await?.state {
            PrState::Merged { sha } => {
                sqlx::query(
                    "update queue_entries set state = 'merged', merged_sha = $2,
                     detail = 'recovered: already merged', updated_at = now() where id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(pool)
                .await?;
            }
            _ => set_state(pool, id, "queued", "requeued after restart").await?,
        }
    }
    Ok(())
}

async fn process<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    github: &str,
    id: i64,
    pr: i32,
    opts: &RunOpts,
) -> Result<Outcome> {
    let mut head_changes = 0;
    loop {
        set_state(pool, id, "updating", "").await?;
        let info = forge.pr(github, pr).await?;
        match &info.state {
            PrState::Merged { sha } => return Ok(Outcome::Merged(sha.clone())),
            PrState::Closed => return Ok(Outcome::Failed("pull request is closed".into())),
            PrState::Open => {}
        }
        let head = match forge.update_branch(github, pr, &info).await? {
            UpdateResult::Conflict => return Ok(Outcome::Failed("conflict with main".into())),
            UpdateResult::Updated(h) | UpdateResult::UpToDate(h) => h,
        };

        set_state(
            pool,
            id,
            "checking",
            &format!("waiting for checks on {head}"),
        )
        .await?;
        let deadline = Instant::now() + opts.timeout;
        loop {
            match forge.checks(github, &head).await? {
                CheckStatus::Success => break,
                CheckStatus::Failure(names) => {
                    return Ok(Outcome::Failed(format!(
                        "checks failed: {}",
                        names.join(", ")
                    )));
                }
                CheckStatus::Pending if Instant::now() >= deadline => {
                    return Ok(Outcome::Failed(format!(
                        "timed out waiting for checks on {head}"
                    )));
                }
                CheckStatus::Pending => sleep(opts.poll).await,
            }
        }

        match forge.merge(github, pr, &head).await? {
            MergeResult::Merged(sha) => return Ok(Outcome::Merged(sha)),
            MergeResult::HeadChanged if head_changes == 0 => head_changes += 1,
            MergeResult::HeadChanged => {
                return Ok(Outcome::Failed("head changed again while merging".into()));
            }
        }
    }
}
