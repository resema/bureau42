//! The panes of the `bureau` workspace: one pane per running agent step
//! (SYS-14), each following that run's transcript.

use crate::Herdr;
use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::PgPool;
use std::path::Path;

/// The workspace bureau42 keeps in its own herdr.
pub const WORKSPACE: &str = "bureau";
/// Label of the pane that runs the daemon.
pub const DAEMON_LABEL: &str = "b42d";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub id: String,
    pub label: Option<String>,
}

/// The label of the pane that follows step run `run_id`.
pub fn run_label(run_id: i64) -> String {
    format!("run-{run_id}")
}

/// `'text'` for a POSIX shell.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command typed into a run's pane.
pub fn follow_command(b42: &Path, run_id: i64) -> String {
    format!(
        "{} step follow {run_id}",
        shell_quote(&b42.display().to_string())
    )
}

/// The id of the workspace labelled `label` in `workspace list` output.
pub fn parse_workspace_id(json: &str, label: &str) -> Result<Option<String>> {
    let v: Value = serde_json::from_str(json).context("herdr workspace list is not JSON")?;
    Ok(v["result"]["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| w["label"].as_str() == Some(label))
        .and_then(|w| w["workspace_id"].as_str().map(str::to_owned)))
}

/// The panes of `pane list` output.
pub fn parse_panes(json: &str) -> Result<Vec<Pane>> {
    let v: Value = serde_json::from_str(json).context("herdr pane list is not JSON")?;
    Ok(v["result"]["panes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Pane {
                id: p["pane_id"].as_str()?.to_owned(),
                label: p["label"].as_str().map(str::to_owned),
            })
        })
        .collect())
}

/// The runs in `running` that have no pane.
pub fn missing_runs(running: &[i64], panes: &[Pane]) -> Vec<i64> {
    running
        .iter()
        .copied()
        .filter(|r| {
            let l = run_label(*r);
            !panes.iter().any(|p| p.label.as_deref() == Some(&l))
        })
        .collect()
}

pub fn workspace_id(h: &Herdr, label: &str) -> Result<Option<String>> {
    parse_workspace_id(&h.run(&["workspace", "list"])?, label)
}

pub fn list_panes(h: &Herdr, workspace: &str) -> Result<Vec<Pane>> {
    parse_panes(&h.run(&["pane", "list", "--workspace", workspace])?)
}

/// Open a pane for every run of `running` that has none; returns those runs.
/// `Ok(vec![])` when the instance is not running or has no `bureau`
/// workspace: no herdr, no panes.
pub fn ensure_run_panes(h: &Herdr, running: &[i64], b42: &Path) -> Result<Vec<i64>> {
    if running.is_empty() || !h.running() {
        return Ok(vec![]);
    }
    let Some(ws) = workspace_id(h, WORKSPACE)? else {
        return Ok(vec![]);
    };
    let panes = list_panes(h, &ws)?;
    // After a herdr restart a run pane comes back with its label but as a
    // plain shell: start the follower in it again.
    let mut done = vec![];
    for run in running {
        let label = run_label(*run);
        if let Some(p) = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(label.as_str()))
            && !pane_runs(h, &p.id, |argv| is_follow(argv, *run))
        {
            h.run(&["pane", "run", &p.id, &follow_command(b42, *run)])?;
            done.push(*run);
        }
    }
    let missing = missing_runs(running, &panes);
    if missing.is_empty() {
        return Ok(done);
    }
    let target = panes
        .iter()
        .find(|p| p.label.as_deref() == Some(DAEMON_LABEL))
        .or(panes.first())
        .map(|p| p.id.clone())
        .context("the bureau workspace has no pane")?;
    for run in &missing {
        let out = h.run(&[
            "pane",
            "split",
            &target,
            "--direction",
            "down",
            "--no-focus",
        ])?;
        let v: Value = serde_json::from_str(&out).context("pane split is not JSON")?;
        let id = v["result"]["pane"]["pane_id"]
            .as_str()
            .context("pane split returned no pane id")?
            .to_owned();
        h.run(&["pane", "rename", &id, &run_label(*run)])?;
        h.run(&["pane", "run", &id, &follow_command(b42, *run)])?;
    }
    done.extend(missing);
    Ok(done)
}

/// The argv of each foreground process of a `pane process-info` answer.
pub fn parse_foreground(json: &str) -> Result<Vec<Vec<String>>> {
    let v: Value = serde_json::from_str(json).context("pane process-info is not JSON")?;
    let procs = v["result"]["process_info"]["foreground_processes"]
        .as_array()
        .context("pane process-info has no foreground processes")?;
    Ok(procs
        .iter()
        .map(|p| {
            p["argv"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect())
}

/// True when a foreground process of `pane` matches. When herdr cannot say,
/// true: better no restart than a second daemon.
pub fn pane_runs(h: &Herdr, pane: &str, matches: impl Fn(&[String]) -> bool) -> bool {
    match h
        .run(&["pane", "process-info", "--pane", pane])
        .and_then(|out| parse_foreground(&out))
    {
        Ok(procs) => procs.iter().any(|argv| matches(argv)),
        Err(_) => true,
    }
}

fn program_is(argv: &[String], name: &str) -> bool {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|f| f == name)
}

/// The process is the daemon.
pub fn is_daemon(argv: &[String]) -> bool {
    program_is(argv, "b42d")
}

/// The process is `b42 step follow <run>`.
pub fn is_follow(argv: &[String], run: i64) -> bool {
    program_is(argv, "b42") && argv[1..] == ["step", "follow", run.to_string().as_str()]
}

/// Runs whose step is running now.
pub async fn running_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(
        sqlx::query_scalar("select id from step_runs where status = 'running' order by id")
            .fetch_all(pool)
            .await?,
    )
}

/// One pass of the pane manager: every running step gets its pane.
pub async fn sync(h: &Herdr, pool: &PgPool, b42: &Path) -> Result<Vec<i64>> {
    let running = running_runs(pool).await?;
    let (h, b42) = (h.clone(), b42.to_path_buf());
    tokio::task::spawn_blocking(move || ensure_run_panes(&h, &running, &b42)).await?
}
