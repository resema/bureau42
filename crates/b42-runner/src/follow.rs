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
                for l in agent.render_line(line.trim_end()) {
                    writeln!(out, "{l}")?;
                }
            }
            out.flush()?;
        }
        if st != "running" {
            for l in agent.render_line(partial.trim()) {
                writeln!(out, "{l}")?;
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

/// The agent `step_runs` recorded for a run; `None` for a run from before it was recorded.
async fn recorded_agent(pool: &PgPool, run_id: i64) -> Result<Option<String>> {
    sqlx::query_scalar("select agent from step_runs where id = $1")
        .bind(run_id)
        .fetch_optional(pool)
        .await?
        .with_context(|| format!("no step run {run_id}"))
}

/// `b42 step follow <run-id>`. `adapter` gives the adapter of the run's recorded agent; the
/// runner knows no CLI itself.
pub async fn run(
    adapter: impl FnOnce(Option<&str>) -> Result<Arc<dyn AgentCli>>,
    run_id: i64,
) -> Result<i32> {
    let pool = b42_store::connect_from_env().await?;
    let agent = adapter(recorded_agent(&pool, run_id).await?.as_deref())?;
    let runs_dir = crate::runner::default_runs_dir();
    follow(
        agent.as_ref(),
        &pool,
        run_id,
        &runs_dir,
        &mut std::io::stdout(),
        Duration::from_millis(500),
    )
    .await?;
    Ok(0)
}
