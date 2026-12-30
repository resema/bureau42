//! CI that does not start (#182): which commits of a repository wait for it, whether the owner
//! was told, and when a commit's CI was last asked to run again. Kept in `repos.ci_outage`, so
//! that the lanes, the queue and a restarted daemon share it. No lane judges a step on such a
//! commit.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often a waiting commit's CI is asked to run again: GitHub does not do it by itself.
/// ASSUMPTION: 30 minutes; GitHub allows 50 attempts of one run.
const RESTART_EVERY: Duration = Duration::from_secs(30 * 60);
/// A commit nothing has looked at for this long (its bug or story was dropped) no longer
/// counts as waiting. ASSUMPTION: one hour.
const FORGOTTEN: Duration = Duration::from_secs(60 * 60);

/// The options of the Inbox item: it only tells, so there is nothing to choose.
pub const OPTIONS: &[&str] = &["ok"];

#[derive(Debug, Default, Serialize, Deserialize)]
struct Outage {
    told: bool,
    /// By commit sha.
    waiting: BTreeMap<String, Wait>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Wait {
    /// Unix seconds.
    seen: u64,
    restarted: u64,
}

/// The subject, title and body of the Inbox item.
pub fn item(github: &str, reason: &str, url: &str) -> (String, String, String) {
    (
        format!("ci {github}"),
        format!("CI does not run on {github}"),
        format!(
            "GitHub did not start the CI job: {reason}\n\n{url}\n\n\
             No step is judged and no rerun is used up. The waiting checks are asked to run \
             again at once and then every {} minutes, and the steps go on once CI runs.",
            RESTART_EVERY.as_secs() / 60
        ),
    )
}

/// Read, change and write the repository's state under a row lock.
async fn change<R>(pool: &PgPool, repo_id: i64, f: impl FnOnce(&mut Outage) -> R) -> Result<R> {
    let mut tx = pool.begin().await?;
    let text: Option<String> =
        sqlx::query_scalar("select ci_outage from repos where id = $1 for update")
            .bind(repo_id)
            .fetch_one(&mut *tx)
            .await
            .context("unknown repo")?;
    let mut outage: Outage = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let out = f(&mut outage);
    sqlx::query("update repos set ci_outage = $2 where id = $1")
        .bind(repo_id)
        .bind(serde_json::to_string(&outage)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(out)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// CI of `sha` did not start. Whether it is time to ask for it to run again: at once for a
/// commit that did not wait yet, so that a `retry` does not only read the old refused check
/// (#223), then every [`RESTART_EVERY`].
pub async fn waits(pool: &PgPool, repo_id: i64, sha: &str) -> Result<bool> {
    let now = now();
    change(pool, repo_id, |o| {
        o.waiting
            .retain(|_, w| now.saturating_sub(w.seen) < FORGOTTEN.as_secs());
        // Nothing waited: this is a new outage.
        if o.waiting.is_empty() {
            o.told = false;
        }
        let first = !o.waiting.contains_key(sha);
        let w = o.waiting.entry(sha.to_owned()).or_insert(Wait {
            seen: now,
            restarted: now,
        });
        w.seen = now;
        let due = first || now.saturating_sub(w.restarted) >= RESTART_EVERY.as_secs();
        if due {
            w.restarted = now;
        }
        due
    })
    .await
}

/// Claim the one Inbox item of this outage: true for one caller only.
pub async fn claim_tell(pool: &PgPool, repo_id: i64) -> Result<bool> {
    change(pool, repo_id, |o| !std::mem::replace(&mut o.told, true)).await
}

/// The item could not be raised: the next pass tries again.
pub async fn untell(pool: &PgPool, repo_id: i64) -> Result<()> {
    change(pool, repo_id, |o| o.told = false).await
}

/// CI of `sha` ran to an end: it waits no longer.
pub async fn ran(pool: &PgPool, repo_id: i64, sha: &str) -> Result<()> {
    let waited: bool = sqlx::query_scalar(
        "select coalesce(strpos(ci_outage, $2) > 0, false) from repos where id = $1",
    )
    .bind(repo_id)
    .bind(format!("\"{sha}\""))
    .fetch_one(pool)
    .await?;
    if waited {
        change(pool, repo_id, |o| {
            o.waiting.remove(sha);
        })
        .await?;
    }
    Ok(())
}
