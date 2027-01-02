//! `b42 step follow`: a run's transcript as readable lines, followed until the
//! run ends (SYS-14: every running step has a pane that shows it).

use anyhow::{Context, Result};
use b42_agent::AgentCli;
use sqlx::PgPool;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A whole transcript as readable text.
pub fn render(agent: &dyn AgentCli, transcript: &str) -> String {
    transcript
        .lines()
        .flat_map(|l| agent.render_line(l))
        .map(|l| l + "\n")
        .collect()
}

/// Where the runner writes the transcript of `run_id`.
pub fn transcript_path(runs_dir: &Path, run_id: i64) -> PathBuf {
    runs_dir.join(run_id.to_string()).join("transcript.jsonl")
}

/// What `step_runs` says about a run: `(status, exit_reason)`.
async fn status(pool: &PgPool, run_id: i64) -> Result<(String, Option<String>)> {
    sqlx::query_as("select status, exit_reason from step_runs where id = $1")
        .bind(run_id)
        .fetch_optional(pool)
        .await?
        .with_context(|| format!("no step run {run_id}"))
}

/// What one transcript line prints as: the adapter's reading of it, or the line
/// as it is when there is no adapter for the run's agent.
fn readable(agent: Option<&dyn AgentCli>, line: &str) -> Vec<String> {
    match agent {
        Some(agent) => agent.render_line(line.trim_end()),
        None => vec![line.strip_suffix('\n').unwrap_or(line).to_owned()],
    }
}

/// The first line of the view of a run whose CLI has no interactive mode.
fn read_only_notice(agent: &dyn AgentCli) -> Option<String> {
    if agent.capabilities().interactive {
        return None;
    }
    let mut name = agent.id().0.to_owned();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    Some(format!(
        "{name} has no live chat yet: this view is read only."
    ))
}

/// Print the run's transcript as it grows; return when the run is over and
/// the file is drained.
pub async fn follow<W: Write>(
    agent: &dyn AgentCli,
    pool: &PgPool,
    run_id: i64,
    runs_dir: &Path,
    out: &mut W,
    poll: Duration,
) -> Result<()> {
    follow_lines(Some(agent), pool, run_id, runs_dir, out, poll).await
}

/// [`follow`], also for a run with no adapter.
async fn follow_lines<W: Write>(
    agent: Option<&dyn AgentCli>,
    pool: &PgPool,
    run_id: i64,
    runs_dir: &Path,
    out: &mut W,
    poll: Duration,
) -> Result<()> {
    let path = transcript_path(runs_dir, run_id);
    let mut offset = 0u64;
    let mut partial = String::new();
    loop {
        // Read the status first: whatever is written before it ended is
        // in the file by the time the status says so.
        let (st, reason) = status(pool, run_id).await?;
        if let Ok(mut f) = std::fs::File::open(&path) {
            f.seek(SeekFrom::Start(offset))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            offset += buf.len() as u64;
            partial.push_str(&String::from_utf8_lossy(&buf));
            while let Some(i) = partial.find('\n') {
                let line: String = partial.drain(..=i).collect();
                for l in readable(agent, &line) {
                    writeln!(out, "{l}")?;
                }
            }
            out.flush()?;
        }
        if st != "running" {
            if !partial.is_empty() {
                for l in readable(agent, &partial) {
                    writeln!(out, "{l}")?;
                }
            }
            match reason {
                Some(r) => writeln!(out, "== run {run_id} {st} ({r})")?,
                None => writeln!(out, "== run {run_id} {st}")?,
            }
            out.flush()?;
            return Ok(());
        }
        tokio::time::sleep(poll).await;
    }
}

/// The agent `step_runs` recorded for a run.
async fn recorded_agent(pool: &PgPool, run_id: i64) -> Result<Option<String>> {
    sqlx::query_scalar("select agent from step_runs where id = $1")
        .bind(run_id)
        .fetch_optional(pool)
        .await?
        .with_context(|| format!("no step run {run_id}"))
}

/// `b42 step follow <run-id>`. `adapter` gives the adapter of the run's recorded agent, `None`
/// for a name it does not know; the runner knows no CLI itself.
pub async fn run(
    adapter: impl FnOnce(Option<&str>) -> Option<Arc<dyn AgentCli>>,
    run_id: i64,
) -> Result<i32> {
    let pool = b42_store::connect_pane_from_env().await?;
    let agent = adapter(recorded_agent(&pool, run_id).await?.as_deref());
    let runs_dir = crate::runner::default_runs_dir();
    let mut out = std::io::stdout();
    if let Some(notice) = agent.as_deref().and_then(read_only_notice) {
        writeln!(out, "{notice}")?;
        out.flush()?;
    }
    follow_lines(
        agent.as_deref(),
        &pool,
        run_id,
        &runs_dir,
        &mut out,
        Duration::from_millis(500),
    )
    .await?;
    Ok(0)
}
