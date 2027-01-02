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

/// Whose plan window holds the runs of `agent`; `None`: none does. A CLI billed per token (that
/// is asked first), one that counts its runs and one without usage readings have none.
/// `ASSUMPTION`: one that claims readings and has no query to read them, which the adapter
/// contract forbids, is judged by Claude's window, as every such CLI was before.
pub fn window_of(agent: &dyn AgentCli) -> Option<&'static str> {
    let caps = agent.capabilities();
    let read = agent.run_window().is_none() && !caps.billed_per_token && caps.usage_readings;
    read.then(|| match agent.usage_query() {
        Some(_) => agent.id().0,
        None => usage::CLAUDE,
    })
}

/// Ask for the usage when it is due. One caller at a time, so an expired reading is read once.
pub async fn refresh(pool: &PgPool, agent: &dyn AgentCli) -> Result<Refresh> {
    let Some(query) = agent.usage_query() else {
        return Ok(Refresh::NotDue);
    };
    let id = agent.id().0;
    let mut tx = pool.begin().await?;
    if !usage::read_due_for(&mut tx, id).await? {
        return Ok(Refresh::NotDue);
    }
    let read = match ask(&query, TIMEOUT).await {
        Ok(u) => {
            // A savepoint: a reading that cannot be stored (an unknown time zone) leaves the
            // transaction usable for the reason.
            let mut save = tx.begin().await?;
            match record(&mut save, id, &u).await {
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
            usage::record_read_failure_for(&mut tx, id, &why).await?;
            Refresh::Failed(why)
        }
    };
    tx.commit().await?;
    Ok(done)
}

/// Record what was read as a reading, like one of a run.
async fn record(conn: &mut PgConnection, agent: &str, u: &PlanUsage) -> Result<()> {
    let now = usage::db_now(conn).await?;
    let seven_day = match &u.seven_day {
        Some(w) => Some(limit(conn, w).await?),
        None => None,
    };
    if !u.five_hour.resets.is_named() {
        return usage::record_unused_reading_for(conn, agent, now, seven_day).await;
    }
    let five_hour = limit(conn, &u.five_hour).await?;
    // A time already past would leave no current reading, and every pass would ask again.
    anyhow::ensure!(
        five_hour.resets_at > now,
        "the reset time read for the 5 h window is already past"
    );
    let reading = Reading {
        at: now,
        five_hour: Some(five_hour),
        seven_day,
    };
    usage::record_reading_on_for(conn, agent, &reading).await
}

async fn limit(conn: &mut PgConnection, w: &UsageWindow) -> Result<RawLimit> {
    let r = &w.resets;
    Ok(RawLimit {
        pct: w.pct,
        resets_at: usage::reset_epoch(conn, r.month, r.day, r.hour, r.minute, &r.zone).await?,
    })
}

/// Run the query with no terminal, in an empty directory, so that no project's settings apply.
/// It is killed after `limit`.
async fn ask(query: &UsageQuery, limit: Duration) -> Result<PlanUsage> {
    let (program, args) = query.command.split_first().context("no usage command")?;
    let dir = tempfile::tempdir().context("cannot create a directory to read the usage in")?;
    let mut command = tokio::process::Command::new(program);
    // In a herdr pane the CLI's hook would report this read's session as the pane's, and
    // herdr would resume it there after a restart (bug #242).
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("HERDR_") {
            command.env_remove(key);
        }
    }
    let child = command
        .args(args)
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(limit, child)
        .await
        .with_context(|| format!("`{program}` did not answer in {} s", limit.as_secs()))?
        .with_context(|| format!("cannot run `{program}`"))?;
    anyhow::ensure!(
        out.status.success(),
        "`{program}` failed ({}): {}",
        out.status,
        quotable(&String::from_utf8_lossy(&out.stderr))
    );
    (query.parse)(&String::from_utf8_lossy(&out.stdout))
}

/// The start of a CLI's error text, fit to be stored and shown: whatever could be a key or a
/// token is replaced. `ASSUMPTION`: those are unbroken stretches of 24 characters or more, or
/// start with `sk-`.
fn quotable(text: &str) -> String {
    let token = |c: char| c.is_ascii_alphanumeric() || "-_.+=~".contains(c);
    let mut out = String::new();
    let mut word = String::new();
    // The last, empty round writes the word the text ends with.
    for c in text.trim().chars().map(Some).chain([None]) {
        match c {
            Some(c) if token(c) => word.push(c),
            _ => {
                if word.len() >= 24 || word.starts_with("sk-") {
                    out.push_str("<redacted>");
                } else {
                    out.push_str(&word);
                }
                word.clear();
                // A control character, NUL above all, cannot be stored.
                out.extend(c.map(|c| if c.is_control() { ' ' } else { c }));
            }
        }
    }
    out.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: String) -> UsageQuery {
        UsageQuery {
            command: vec!["sh".into(), "-c".into(), script],
            parse: |_| anyhow::bail!("not parsed here"),
        }
    }

    #[tokio::test]
    async fn sys38_a_read_that_hangs_is_killed_at_its_time_limit() {
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("pid");
        let query = sh(format!("echo $$ > {}; exec sleep 60", pid.display()));
        let why = ask(&query, Duration::from_secs(2)).await.unwrap_err();
        assert!(why.to_string().contains("did not answer in 2 s"), "{why:#}");
        let pid = std::fs::read_to_string(pid).unwrap();
        let alive = || {
            std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        for _ in 0..100 {
            if !alive() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the read still runs as process {pid}");
    }

    #[tokio::test]
    async fn sys38_the_reason_of_a_failed_read_carries_no_secret() {
        let query = sh(
            "printf 'bad key sk-ant-x1, token \"abcdefghij0123456789ABCDEFGH\"\\0 end' >&2; exit 3"
                .into(),
        );
        let why = format!("{:#}", ask(&query, TIMEOUT).await.unwrap_err());
        assert!(
            why.ends_with("bad key <redacted>, token \"<redacted>\"  end"),
            "{why}"
        );
    }
}
