//! The panes of the `bureau` workspace: one pane per running agent step
//! (SYS-14), each following that run's transcript, on the `runs` tab and
//! closed 10 minutes after the run ended (SYS-29). The `runs` tab also holds the `daemon`
//! pane (SYS-33), at the top.

use crate::Herdr;
use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::PgPool;
use std::path::Path;

/// The workspace bureau42 keeps in its own herdr.
pub const WORKSPACE: &str = "bureau";
/// Label of the pane that runs the daemon: on the `runs` tab (SYS-33).
pub const DAEMON_LABEL: &str = "daemon";
/// What the daemon pane was called while it sat on the board tab. A workspace made before
/// SYS-33 still has it; `b42 up` moves the daemon out of it (see `layout::plan_migration`).
pub const LEGACY_DAEMON_LABEL: &str = "b42d";
/// Label of the tab that holds the run panes (SYS-29).
pub const RUNS_TAB: &str = "runs";
/// Share of the `daemon` pane that a run pane split off it leaves to the daemon: its log is a
/// strip above the runs (`ASSUMPTION`: 20 %, not confirmed by the owner).
pub const KEEP_DAEMON_ROW: f32 = 0.2;
/// Minutes a run's pane stays open after the run ended (SYS-29).
pub const RUN_PANE_KEEP_MIN: i64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub id: String,
    pub label: Option<String>,
    pub tab_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub label: Option<String>,
    pub workspace_id: Option<String>,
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

/// What an interactive run's pane runs (ADR-0009): wait for the run's container, then attach to
/// its Claude session. ASSUMPTION: detach keys ctrl-] (the default ctrl-p ctrl-q would eat
/// ctrl-p in Claude's input).
pub fn attach_command(run_id: i64) -> String {
    let name = format!("b42-run-{run_id}");
    format!(
        "until docker inspect {name} >/dev/null 2>&1; do sleep 1; done; \
         docker attach --detach-keys=ctrl-] {name}"
    )
}

/// The one place that decides what a run's pane runs: the attach command for an interactive
/// run, `b42 step follow` for a headless one.
pub fn pane_command(b42: &Path, run_id: i64, interactive: bool) -> String {
    if interactive {
        attach_command(run_id)
    } else {
        follow_command(b42, run_id)
    }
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
                tab_id: p["tab_id"].as_str().map(str::to_owned),
            })
        })
        .collect())
}

/// The tabs of `tab list` output.
pub fn parse_tabs(json: &str) -> Result<Vec<Tab>> {
    let v: Value = serde_json::from_str(json).context("herdr tab list is not JSON")?;
    Ok(v["result"]["tabs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some(Tab {
                id: t["tab_id"].as_str()?.to_owned(),
                label: t["label"].as_str().map(str::to_owned),
                workspace_id: t["workspace_id"].as_str().map(str::to_owned),
            })
        })
        .collect())
}

/// The id of the tab `tab create` made. ASSUMPTION: the answer carries it at
/// `result.tab.tab_id` or `result.tab_id`; anything else gives `None` and the
/// caller lists the tabs.
pub fn parse_created_tab(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    v["result"]["tab"]["tab_id"]
        .as_str()
        .or_else(|| v["result"]["tab_id"].as_str())
        .map(str::to_owned)
}

/// The run a pane label `run-<id>` names.
pub fn run_of_label(label: &str) -> Option<i64> {
    label.strip_prefix("run-")?.parse().ok()
}

/// The run panes that are over: their run is not running and did not end
/// within the last 10 minutes (`recent`), or is unknown.
pub fn expired_run_panes<'a>(panes: &'a [Pane], running: &[i64], recent: &[i64]) -> Vec<&'a Pane> {
    panes
        .iter()
        .filter(|p| {
            p.label
                .as_deref()
                .and_then(run_of_label)
                .is_some_and(|r| !running.contains(&r) && !recent.contains(&r))
        })
        .collect()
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

pub fn list_tabs(h: &Herdr) -> Result<Vec<Tab>> {
    parse_tabs(&h.run(&["tab", "list"])?)
}

fn find_runs_tab(h: &Herdr, ws: &str) -> Result<Option<String>> {
    Ok(list_tabs(h)?
        .into_iter()
        .find(|t| t.workspace_id.as_deref() == Some(ws) && t.label.as_deref() == Some(RUNS_TAB))
        .map(|t| t.id))
}

/// The `runs` tab of workspace `ws`, created when missing; with whether it
/// was created now.
fn runs_tab(h: &Herdr, ws: &str) -> Result<(String, bool)> {
    if let Some(id) = find_runs_tab(h, ws)? {
        return Ok((id, false));
    }
    let out = h.run(&[
        "tab",
        "create",
        "--workspace",
        ws,
        "--label",
        RUNS_TAB,
        "--no-focus",
    ])?;
    let id = match parse_created_tab(&out) {
        Some(id) => id,
        None => find_runs_tab(h, ws)?.context("tab create made no `runs` tab")?,
    };
    Ok((id, true))
}

/// Keep the run panes in order for the runs in `running` and `recent` (ended
/// within the last 10 minutes): close the panes of runs that are over, give a
/// restarted pane its follower again, open a pane on the `runs` tab for every
/// running run that has none. Returns the runs whose follower was started.
/// `Ok(vec![])` when the instance is not running or has no `bureau`
/// workspace: no herdr, no panes.
pub fn ensure_run_panes(
    h: &Herdr,
    running: &[i64],
    recent: &[i64],
    b42: &Path,
) -> Result<Vec<i64>> {
    ensure_run_panes_for(h, running, recent, &[], b42)
}

/// As `ensure_run_panes`; the runs in `interactive` get the attach command in their pane.
pub fn ensure_run_panes_for(
    h: &Herdr,
    running: &[i64],
    recent: &[i64],
    interactive: &[i64],
    b42: &Path,
) -> Result<Vec<i64>> {
    if !h.running() {
        return Ok(vec![]);
    }
    let Some(ws) = workspace_id(h, WORKSPACE)? else {
        return Ok(vec![]);
    };
    let mut panes = list_panes(h, &ws)?;
    // SYS-29: close a run's pane 10 minutes after the run ended, and any run
    // pane of an unknown run (an old instance), wherever it is.
    let expired: Vec<String> = expired_run_panes(&panes, running, recent)
        .iter()
        .map(|p| p.id.clone())
        .collect();
    for id in &expired {
        h.run(&["pane", "close", id])?;
    }
    panes.retain(|p| !expired.contains(&p.id));
    // After a herdr restart a run pane comes back with its label but as a
    // plain shell: start the follower in it again.
    let mut done = vec![];
    for run in running {
        let label = run_label(*run);
        if let Some(p) = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(label.as_str()))
            && !pane_runs(h, &p.id, |argv| {
                if interactive.contains(run) {
                    is_attach(argv, *run)
                } else {
                    is_follow(argv, *run)
                }
            })
        {
            let cmd = pane_command(b42, *run, interactive.contains(run));
            h.run(&["pane", "run", &p.id, &cmd])?;
            done.push(*run);
        }
    }
    let missing = missing_runs(running, &panes);
    if missing.is_empty() {
        return Ok(done);
    }
    let (tab, created) = runs_tab(h, &ws)?;
    if created {
        // The new tab has one pane of its own.
        panes = list_panes(h, &ws)?;
    }
    let mut on_tab: Vec<Pane> = panes
        .into_iter()
        .filter(|p| p.tab_id.as_deref() == Some(tab.as_str()))
        .collect();
    for run in &missing {
        let label = run_label(*run);
        let run_panes: Vec<&Pane> = on_tab
            .iter()
            .filter(|p| p.label.as_deref().and_then(run_of_label).is_some())
            .collect();
        let id = match largest_run_pane(h, &run_panes) {
            // Later run panes split off the largest run pane, downwards, so the panes stay
            // about even (halving the newest one left the fifth pane 3 rows tall).
            Some(big) => {
                let out = h.run(&["pane", "split", &big, "--direction", "down", "--no-focus"])?;
                let v: Value = serde_json::from_str(&out).context("pane split is not JSON")?;
                v["result"]["pane"]["pane_id"]
                    .as_str()
                    .context("pane split returned no pane id")?
                    .to_owned()
            }
            // The first run takes a pane of the tab that has no label yet (the tab's own
            // first pane); with only the `daemon` pane there it splits that one, below it.
            None => match on_tab.iter().find(|p| p.label.is_none()) {
                Some(own) => own.id.clone(),
                None => {
                    let daemon = on_tab
                        .iter()
                        .find(|p| p.label.as_deref() == Some(DAEMON_LABEL))
                        .or(on_tab.first())
                        .context("the runs tab has no pane")?;
                    split_pane(h, &daemon.id, KEEP_DAEMON_ROW)?
                }
            },
        };
        h.run(&["pane", "rename", &id, &label])?;
        let cmd = pane_command(b42, *run, interactive.contains(run));
        h.run(&["pane", "run", &id, &cmd])?;
        match on_tab.iter_mut().find(|p| p.id == id) {
            Some(p) => p.label = Some(label),
            None => on_tab.push(Pane {
                id,
                label: Some(label),
                tab_id: Some(tab.clone()),
            }),
        }
    }
    done.extend(missing);
    Ok(done)
}

/// Split `pane` downwards, leaving `keep` of it to the old pane; the id of the new pane.
fn split_pane(h: &Herdr, pane: &str, keep: f32) -> Result<String> {
    let keep = keep.to_string();
    let out = h.run(&[
        "pane",
        "split",
        pane,
        "--direction",
        "down",
        "--ratio",
        &keep,
        "--no-focus",
    ])?;
    let v: Value = serde_json::from_str(&out).context("pane split is not JSON")?;
    Ok(v["result"]["pane"]["pane_id"]
        .as_str()
        .context("pane split returned no pane id")?
        .to_owned())
}

/// The pane that runs the daemon (SYS-33): the pane labelled `daemon`, else a new one on the
/// `runs` tab, which is created when missing. A pane of the tab that has no label takes the
/// role; with only run panes on the tab the daemon pane is split off the first of them, below
/// it. Returns the pane and whether it was made now. The label is set here.
pub fn ensure_daemon_pane(h: &Herdr, ws: &str) -> Result<(String, bool)> {
    let mut panes = list_panes(h, ws)?;
    if let Some(p) = panes
        .iter()
        .find(|p| p.label.as_deref() == Some(DAEMON_LABEL))
    {
        return Ok((p.id.clone(), false));
    }
    let (tab, created) = runs_tab(h, ws)?;
    if created {
        // The new tab has one pane of its own.
        panes = list_panes(h, ws)?;
    }
    let on_tab: Vec<&Pane> = panes
        .iter()
        .filter(|p| p.tab_id.as_deref() == Some(tab.as_str()))
        .collect();
    let id = match on_tab.iter().find(|p| p.label.is_none()) {
        Some(own) => own.id.clone(),
        None => {
            let first = on_tab.first().context("the runs tab has no pane")?;
            // The run pane keeps the larger share; the daemon's strip is below it.
            split_pane(h, &first.id, 1.0 - KEEP_DAEMON_ROW)?
        }
    };
    h.run(&["pane", "rename", &id, DAEMON_LABEL])?;
    Ok((id, true))
}

/// The area (width x height) of each pane in a `pane layout` answer.
/// Herdr 0.9.5 schema: `result.layout.panes[]` with `pane_id` and `rect{x,y,width,height}`.
pub fn parse_pane_areas(json: &str) -> Result<Vec<(String, u64)>> {
    let v: Value = serde_json::from_str(json).context("herdr pane layout is not JSON")?;
    let panes = v["result"]["layout"]["panes"]
        .as_array()
        .context("pane layout has no panes")?;
    Ok(panes
        .iter()
        .filter_map(|p| {
            let r = &p["rect"];
            Some((
                p["pane_id"].as_str()?.to_owned(),
                r["width"].as_u64()? * r["height"].as_u64()?,
            ))
        })
        .collect())
}

/// The run pane with the largest area (the first of equals), by `pane layout`. When the layout
/// cannot be read, the last run pane.
fn largest_run_pane(h: &Herdr, run_panes: &[&Pane]) -> Option<String> {
    let last = run_panes.last()?;
    let areas = h
        .run(&["pane", "layout", "--pane", &last.id])
        .and_then(|out| parse_pane_areas(&out))
        .unwrap_or_default();
    let best = run_panes
        .iter()
        .filter_map(|p| {
            areas
                .iter()
                .find(|(id, _)| *id == p.id)
                .map(|(_, a)| (p.id.clone(), *a))
        })
        .fold(None::<(String, u64)>, |best, cur| match best {
            Some(b) if b.1 >= cur.1 => Some(b),
            _ => Some(cur),
        });
    Some(best.map_or_else(|| last.id.clone(), |(id, _)| id))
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

/// The process belongs to an interactive run's pane: the attach, or the wait for the container
/// before it (`docker inspect`, `sleep`).
pub fn is_attach(argv: &[String], run: i64) -> bool {
    let name = format!("b42-run-{run}");
    (program_is(argv, "docker") && argv.contains(&name)) || program_is(argv, "sleep")
}

/// Runs whose step is running now.
pub async fn running_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(
        sqlx::query_scalar("select id from step_runs where status = 'running' order by id")
            .fetch_all(pool)
            .await?,
    )
}

/// Running runs that are interactive (they have a Claude session id).
pub async fn interactive_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "select id from step_runs where status = 'running' and session_id is not null order by id",
    )
    .fetch_all(pool)
    .await?)
}

/// Runs that ended less than 10 minutes ago (their panes stay for now).
pub async fn recent_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "select id from step_runs where status <> 'running' and ended_at is not null \
         and ended_at > now() - make_interval(mins => $1) order by id",
    )
    .bind(RUN_PANE_KEEP_MIN as i32)
    .fetch_all(pool)
    .await?)
}

/// One pass of the pane manager: every running step gets its pane on the
/// `runs` tab, the panes of runs over for 10 minutes are closed.
pub async fn sync(h: &Herdr, pool: &PgPool, b42: &Path) -> Result<Vec<i64>> {
    let running = running_runs(pool).await?;
    let recent = recent_runs(pool).await?;
    let interactive = interactive_runs(pool).await?;
    let (h, b42) = (h.clone(), b42.to_path_buf());
    tokio::task::spawn_blocking(move || {
        ensure_run_panes_for(&h, &running, &recent, &interactive, &b42)
    })
    .await?
}
