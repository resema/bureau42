//! Reads the plan's actual usage on the host when no current reading exists (SYS-38), with the
//! adapter's [`UsageQuery`], and records it as the readings of runs are.

use anyhow::{Context, Result};
use b42_agent::{AgentCli, PlanUsage, UsageQuery, UsageWindow};
use b42_store::usage::{self, RawLimit, Reading};
use sqlx::{Acquire, PgConnection, PgPool};
use std::process::Stdio;
use std::time::Duration;

/// `ASSUMPTION`: a read that takes longer has failed (it takes under a second).
const TIMEOUT: Duration = Duration::from_secs(30);

/// What [`refresh`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    /// Nothing to do: a current reading exists, the last failure is under a minute old, or
    /// the adapter cannot ask.
    NotDue,
    Read,
    /// It was asked and the usage cannot be read; why.
    Failed(String),
}

/// Ask for the usage when it is due. One caller at a time, so an expired reading is read once.
pub async fn refresh(pool: &PgPool, agent: &dyn AgentCli) -> Result<Refresh> {
    let Some(query) = agent.usage_query() else {
        return Ok(Refresh::NotDue);
    };
    let mut tx = pool.begin().await?;
    if !usage::read_due(&mut tx).await? {
        return Ok(Refresh::NotDue);
    }
    let read = match ask(&query).await {
        Ok(u) => {
            // A savepoint: a reading that cannot be stored (an unknown time zone) leaves the
            // transaction usable for the reason.
            let mut save = tx.begin().await?;
            match record(&mut save, &u).await {
                Ok(()) => save.commit().await.map_err(Into::into),
                Err(e) => {
                    save.rollback().await?;
                    Err(e)
                }
            }
        }
        Err(e) => Err(e),
    };
    let done = match read {
        Ok(()) => Refresh::Read,
        Err(e) => {
            let why = format!("{e:#}");
            usage::record_read_failure(&mut tx, &why).await?;
            Refresh::Failed(why)
        }
    };
    tx.commit().await?;
    Ok(done)
}

/// Record what was read as a reading, like one of a run.
async fn record(conn: &mut PgConnection, u: &PlanUsage) -> Result<()> {
    let now = usage::db_now(conn).await?;
    let five_hour = limit(conn, &u.five_hour).await?;
    // A time already past would leave no current reading, and every pass would ask again.
    anyhow::ensure!(
        five_hour.resets_at > now,
        "the reset time read for the 5 h window is already past"
    );
    let seven_day = match &u.seven_day {
        Some(w) => Some(limit(conn, w).await?),
        None => None,
    };
    let reading = Reading {
        at: now,
        five_hour: Some(five_hour),
        seven_day,
    };
    usage::record_reading_on(conn, None, &reading).await
}

async fn limit(conn: &mut PgConnection, w: &UsageWindow) -> Result<RawLimit> {
    let r = &w.resets;
    Ok(RawLimit {
        pct: w.pct,
        resets_at: usage::reset_epoch(conn, r.month, r.day, r.hour, r.minute, &r.zone).await?,
    })
}

/// Run the query with no terminal, in an empty directory, so that no project's settings apply.
async fn ask(query: &UsageQuery) -> Result<PlanUsage> {
    let (program, args) = query.command.split_first().context("no usage command")?;
    let dir = tempfile::tempdir().context("cannot create a directory to read the usage in")?;
    let child = tokio::process::Command::new(program)
        .args(args)
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(TIMEOUT, child)
        .await
        .with_context(|| format!("`{program}` did not answer in {} s", TIMEOUT.as_secs()))?
        .with_context(|| format!("cannot run `{program}`"))?;
    anyhow::ensure!(
        out.status.success(),
        "`{program}` failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
            .trim()
            .chars()
            .take(200)
            .collect::<String>()
    );
    (query.parse)(&String::from_utf8_lossy(&out.stdout))
}
