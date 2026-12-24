//! `b42 step follow`: a run's transcript as readable lines, followed until the
//! run ends (SYS-14: every running step has a pane that shows it).

use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::PgPool;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const HINT_MAX: usize = 100;

fn clip(s: &str) -> String {
    let first = s.lines().next().unwrap_or("").trim();
    if first.chars().count() > HINT_MAX {
        let cut: String = first.chars().take(HINT_MAX).collect();
        format!("{cut}...")
    } else {
        first.to_owned()
    }
}

/// The one input field worth showing next to a tool name.
fn tool_hint(input: &Value) -> String {
    for key in ["command", "file_path", "path", "pattern", "description"] {
        if let Some(s) = input.get(key).and_then(Value::as_str) {
            return clip(s);
        }
    }
    String::new()
}

/// The readable lines of one transcript line; empty for what is not worth
/// showing (tool results, thinking, usage, malformed lines).
pub fn render_line(line: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    match v["type"].as_str() {
        Some("system") if v["subtype"].as_str() == Some("init") => {
            vec![format!(
                "== session started ({})",
                v["model"].as_str().unwrap_or("?")
            )]
        }
        Some("assistant") => {
            let mut out = Vec::new();
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => {
                        for (i, l) in block["text"].as_str().unwrap_or("").lines().enumerate() {
                            if l.trim().is_empty() {
                                continue;
                            }
                            out.push(format!("{} {l}", if i == 0 { ">" } else { " " }));
                        }
                    }
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or("?");
                        let hint = tool_hint(&block["input"]);
                        out.push(if hint.is_empty() {
                            format!("-> {name}")
                        } else {
                            format!("-> {name}  {hint}")
                        });
                    }
                    _ => {}
                }
            }
            out
        }
        // Session JSONL (interactive runs): what was typed, one line.
        Some("user") => crate::session::user_text(&v)
            .map(|t| vec![format!("< {}", clip(&t))])
            .unwrap_or_default(),
        Some("result") => {
            let ok = !v["is_error"].as_bool().unwrap_or(false);
            vec![format!(
                "== agent finished: {}",
                v["subtype"]
                    .as_str()
                    .unwrap_or(if ok { "success" } else { "error" })
            )]
        }
        _ => vec![],
    }
}

/// A whole transcript as readable text.
pub fn render(transcript: &str) -> String {
    transcript
        .lines()
        .flat_map(render_line)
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
                for l in render_line(line.trim_end()) {
                    writeln!(out, "{l}")?;
                }
            }
            out.flush()?;
        }
        if st != "running" {
            for l in render_line(partial.trim()) {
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

/// `b42 step follow <run-id>`.
pub async fn run(run_id: i64) -> Result<i32> {
    let pool = b42_store::connect_from_env().await?;
    let runs_dir = crate::runner::default_runs_dir();
    follow(
        &pool,
        run_id,
        &runs_dir,
        &mut std::io::stdout(),
        Duration::from_millis(500),
    )
    .await?;
    Ok(0)
}
