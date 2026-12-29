//! The panes of the `bureau` workspace: one pane per running agent step
//! (SYS-14), each following that run's transcript, on the `runs` tab and
//! closed 10 minutes after the run ended (SYS-29). The `runs` tab also holds a fixed strip
//! along its bottom (20 %, SYS-46): the `daemon` pane (SYS-33) and the `cli` pane, as columns.
//! Above the strip sit the `runs` pane, a placeholder that the run panes split off, and the run
//! panes themselves.

use crate::Herdr;
use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::PgPool;
use std::path::{Path, PathBuf};

/// The workspace bureau42 keeps in its own herdr.
pub const WORKSPACE: &str = "bureau";
/// Label of the pane that runs the daemon: a column of the strip on the `runs` tab (SYS-33).
pub const DAEMON_LABEL: &str = "daemon";
/// Label of the strip's interactive shell: where the owner runs `b42` commands, and can start
/// another daemon (SYS-46).
pub const CLI_LABEL: &str = "cli";
/// Label of the cost line pane that the strip had until 2026-12-24 (owner decision: not needed
/// in the strip). `b42 up` closes a leftover one.
pub const LEGACY_COST_LINE_LABEL: &str = "cost-line";
/// What the daemon pane was called while it sat on the board tab. A workspace made before
/// SYS-33 still has it; `b42 up` moves the daemon out of it (see `layout::plan_migration`).
pub const LEGACY_DAEMON_LABEL: &str = "b42d";
/// Label of the tab that holds the run panes (SYS-29).
pub const RUNS_TAB: &str = "runs";
/// Label of the pane at the top of the `runs` tab that the run panes split off: it holds the
/// place while no run exists, so the strip never moves to the top (a pane label, not the tab's).
pub const RUNS_PANE_LABEL: &str = "runs";
/// Share of the tab's height that the run area keeps above the strip: the strip is 20 % (owner,
/// 2026-12-24).
pub const KEEP_RUNS_ROW: f32 = 0.8;
/// Share of the `runs` pane that a run pane split off it leaves to it. `ASSUMPTION`: 10 %, a
/// few rows for the hint; not confirmed by the owner.
pub const KEEP_HINT_ROW: f32 = 0.1;
/// Share of its width that the first run pane keeps when the second is split off to its right.
/// `ASSUMPTION`: 2/3, so that three runs (the cap, G3) make three even columns; two runs then
/// stand 67 | 33.
pub const KEEP_FIRST_RUN_COLUMN: f32 = 0.67;
/// Minutes a run's pane stays open after the run ended (SYS-29).
pub const RUN_PANE_KEEP_MIN: i64 = 10;

/// What starts a strip column's program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The caller: `b42 up` types the daemon's command into the `daemon` pane.
    Caller,
    /// The owner's `$SHELL`, a login shell, in the checkout.
    Shell,
    /// `b42 <args>`.
    B42(&'static str),
}

/// A column of the strip along the bottom of the `runs` tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub label: &'static str,
    /// Share of the strip's width, in percent; the shares of all columns need not add to 100.
    pub share: u32,
    pub start: Start,
}

/// The columns of the strip, left to right. A new column is one entry here; the layout tree,
/// the splits, the restart after a herdr restart and the look test follow. `ASSUMPTION`: 50 %
/// daemon, 50 % cli (owner, 2026-12-24: the cost line is not in the strip).
pub const STRIP: [Column; 2] = [
    Column {
        label: DAEMON_LABEL,
        share: 50,
        start: Start::Caller,
    },
    Column {
        label: CLI_LABEL,
        share: 50,
        start: Start::Shell,
    },
];

/// The share that column `i` keeps when the room of columns `i..` is split between it and the
/// columns after it: what `herdr pane split --ratio` and the layout tree take.
pub fn strip_keep(cols: &[Column], i: usize) -> f32 {
    let rest: u32 = cols[i..].iter().map(|c| c.share).sum();
    cols[i].share as f32 / rest as f32
}

/// What the strip's panes need to know.
#[derive(Debug, Clone)]
pub struct StripOpts {
    pub b42: PathBuf,
    /// bureau42's checkout: the `cli` pane's working directory.
    pub repo: PathBuf,
    /// The owner's shell.
    pub shell: PathBuf,
}

/// The owner's shell: `$SHELL`, else `/bin/sh`.
pub fn user_shell() -> PathBuf {
    std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map_or_else(|| "/bin/sh".into(), PathBuf::from)
}

/// The command typed into the `cli` pane: a login shell in the checkout. A pane starts a plain
/// non-login `sh` (the instance's config), so the shell replaces it.
pub fn cli_command(repo: &Path, shell: &Path) -> String {
    format!(
        "cd {} && exec {} -l",
        shell_quote(&repo.display().to_string()),
        shell_quote(&shell.display().to_string())
    )
}

/// The command typed into the `runs` pane: a line of hint, then wait for good.
pub fn hint_command() -> String {
    "echo 'step runs open below this line'; exec tail -f /dev/null".to_owned()
}

/// What `col`'s pane runs; `None` when the caller starts it.
pub fn column_command(col: &Column, o: &StripOpts) -> Option<String> {
    match col.start {
        Start::Caller => None,
        Start::Shell => Some(cli_command(&o.repo, &o.shell)),
        Start::B42(args) => Some(format!(
            "{} {args}",
            shell_quote(&o.b42.display().to_string())
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub id: String,
    pub label: Option<String>,
    pub tab_id: Option<String>,
    /// Why herdr could not restore the pane; it then never gets a terminal (bug #242).
    pub restore_error: Option<String>,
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
                restore_error: p["restore_error"].as_str().map(str::to_owned),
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
            && needs_start(h, &p.id, |argv| {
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
        // Run panes stand side by side (SYS-46): the second splits the first to the right
        // (`KEEP_FIRST_RUN_COLUMN` of the width stays with the first, so that the third, which
        // splits the widest pane in half, makes three even columns); from the fourth on the
        // largest pane splits downwards, which fills a grid (halving the newest one left the
        // fifth pane 3 rows tall).
        let id = match run_panes.len() {
            0 => None,
            1 => Some((
                run_panes[0].id.clone(),
                "right",
                Some(KEEP_FIRST_RUN_COLUMN),
            )),
            2 => biggest_run_pane(h, &run_panes, |w, _| w).map(|p| (p, "right", None)),
            _ => biggest_run_pane(h, &run_panes, |w, h| w * h).map(|p| (p, "down", None)),
        };
        let id = match id {
            Some((target, dir, keep)) => {
                let keep = keep.map(|k: f32| k.to_string());
                let mut a = vec!["pane", "split", &target, "--direction", dir];
                if let Some(k) = &keep {
                    a.extend(["--ratio", k]);
                }
                a.push("--no-focus");
                let out = h.run(&a)?;
                let v: Value = serde_json::from_str(&out).context("pane split is not JSON")?;
                v["result"]["pane"]["pane_id"]
                    .as_str()
                    .context("pane split returned no pane id")?
                    .to_owned()
            }
            // The first run splits the `runs` pane (SYS-46), below it, which keeps a few rows
            // for its hint; the strip below stays where it is. A tab without that pane (not
            // yet laid out by `b42 up`) gives the run its own first pane, with no label yet,
            // else splits its first pane in half.
            None => match on_tab
                .iter()
                .find(|p| p.label.as_deref() == Some(RUNS_PANE_LABEL))
            {
                Some(top) => split_pane(h, &top.id, "down", KEEP_HINT_ROW, None)?,
                None => match on_tab.iter().find(|p| p.label.is_none()) {
                    Some(own) => own.id.clone(),
                    None => {
                        let first = on_tab.first().context("the runs tab has no pane")?;
                        split_pane(h, &first.id, "down", 0.5, None)?
                    }
                },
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
                restore_error: None,
            }),
        }
    }
    done.extend(missing);
    Ok(done)
}

/// Split `pane` in `dir` (`right` or `down`), leaving `keep` of it to the old pane, and with
/// `cwd` as the new pane's working directory; the id of the new pane.
fn split_pane(h: &Herdr, pane: &str, dir: &str, keep: f32, cwd: Option<&Path>) -> Result<String> {
    let keep = keep.to_string();
    let cwd = cwd.map(|c| c.display().to_string());
    let mut a = vec!["pane", "split", pane, "--direction", dir, "--ratio", &keep];
    if let Some(c) = &cwd {
        a.extend(["--cwd", c]);
    }
    a.push("--no-focus");
    let out = h.run(&a)?;
    let v: Value = serde_json::from_str(&out).context("pane split is not JSON")?;
    Ok(v["result"]["pane"]["pane_id"]
        .as_str()
        .context("pane split returned no pane id")?
        .to_owned())
}

/// Where a rebuilt strip starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seed {
    /// The daemon's own pane, which stays alive: a new pane is split off below it and the daemon
    /// pane is moved below that one.
    Daemon(String),
    /// A pane of the tab that is alone and has no label: it becomes the `runs` pane.
    Own(String),
    /// Every pane of the tab is in the way: a new pane is split off this one, becomes the `runs`
    /// pane, and the old panes are closed.
    SplitOff(String),
}

/// What `b42 up` must do about the strip of the `runs` tab. Pure: it only looks at the panes of
/// the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripPlan {
    /// The `runs` pane and every column are there.
    Ready,
    /// The `runs` pane and the first column are there but a column is missing: `have` holds the
    /// pane of each column of `STRIP`, `None` for a missing one. A missing column is split off
    /// the pane of the column before it, to its right, so it also fits between two columns.
    AddColumns { have: Vec<Option<String>> },
    /// The strip is not there or not whole, so the tab is built again from `seed`: the panes
    /// in `close` go (the run panes, which the pane manager opens again for the runs that still
    /// run; a half strip). The daemon pane is never in `close`.
    Rebuild { seed: Seed, close: Vec<String> },
}

/// Plan the strip from the panes of the `runs` tab. A tab built the old way (the `daemon` pane
/// on top, or at the bottom, with run panes beside it) has no `runs` pane and gets `Rebuild`.
pub fn plan_strip(on_tab: &[Pane]) -> StripPlan {
    let by = |label: &str| {
        on_tab
            .iter()
            .find(|p| p.label.as_deref() == Some(label))
            .map(|p| p.id.clone())
    };
    let cols: Vec<Option<String>> = STRIP.iter().map(|c| by(c.label)).collect();
    if by(RUNS_PANE_LABEL).is_some() {
        if cols.iter().all(Option::is_some) {
            return StripPlan::Ready;
        }
        // The first column (the daemon) is what the others hang on.
        if cols[0].is_some() {
            return StripPlan::AddColumns { have: cols };
        }
    }
    let Some(first) = on_tab.first() else {
        // No pane: the caller makes the tab first, so this does not happen; nothing to seed.
        return StripPlan::Ready;
    };
    match &cols[0] {
        Some(daemon) => StripPlan::Rebuild {
            seed: Seed::Daemon(daemon.clone()),
            close: on_tab
                .iter()
                .filter(|p| p.id != *daemon)
                .map(|p| p.id.clone())
                .collect(),
        },
        None if on_tab.len() == 1 && first.label.is_none() => StripPlan::Rebuild {
            seed: Seed::Own(first.id.clone()),
            close: vec![],
        },
        None => StripPlan::Rebuild {
            seed: Seed::SplitOff(first.id.clone()),
            close: on_tab.iter().map(|p| p.id.clone()).collect(),
        },
    }
}

/// Make the columns of `STRIP` that `have` lacks, each off the pane of the column before it, to
/// its right, and start the programs that are not the caller's. `have` holds the pane of each
/// column, `None` for a missing one; the first must exist. Returns the labels started.
///
/// A column made while a later one exists (`cost` between `daemon` and an older strip's `cli`)
/// splits its neighbour by the two shares alone, since the old pane is not as wide as the
/// list assumes: the result is only about the shares. `ASSUMPTION`.
fn add_columns(h: &Herdr, have: &[Option<String>], o: &StripOpts) -> Result<Vec<&'static str>> {
    let mut started = vec![];
    let mut prev = have[0].clone().context("the strip has no first column")?;
    for (i, col) in STRIP.iter().enumerate().skip(1) {
        if let Some(id) = &have[i] {
            prev = id.clone();
            continue;
        }
        let keep = if have[i + 1..].iter().any(Option::is_some) {
            let before = STRIP[i - 1].share as f32;
            before / (before + col.share as f32)
        } else {
            strip_keep(&STRIP, i - 1)
        };
        let cwd = matches!(col.start, Start::Shell).then_some(o.repo.as_path());
        let id = split_pane(h, &prev, "right", keep, cwd)?;
        h.run(&["pane", "rename", &id, col.label])?;
        if let Some(cmd) = column_command(col, o) {
            h.run(&["pane", "run", &id, &cmd])?;
            started.push(col.label);
        }
        prev = id;
    }
    Ok(started)
}

/// The panes of the strip (SYS-46) and the daemon's pane among them: the pane labelled
/// `daemon`, else a new one. The `runs` tab is created when missing. Along the bottom of the
/// tab, 20 % high, the columns of [`STRIP`] stand side by side; above them the `runs` pane (a
/// hint) holds the place that the run panes split off. A tab built the old way is rebuilt
/// (`plan_strip`): its daemon pane is kept alive and moved to the bottom; when herdr cannot
/// move it, it is closed and made again (the caller starts the daemon in a pane made now).
/// Returns the daemon's pane and whether it was made now. Labels and the programs of every pane
/// but the daemon are set here.
pub fn ensure_strip(h: &Herdr, ws: &str, o: &StripOpts) -> Result<(String, bool)> {
    let mut panes = list_panes(h, ws)?;
    let (tab, created) = runs_tab(h, ws)?;
    if created {
        // The new tab has one pane of its own.
        panes = list_panes(h, ws)?;
    }
    let mut on_tab: Vec<Pane> = panes
        .into_iter()
        .filter(|p| p.tab_id.as_deref() == Some(tab.as_str()))
        .collect();
    // The cost line column is gone from the strip: close a leftover pane.
    for p in on_tab
        .iter()
        .filter(|p| p.label.as_deref() == Some(LEGACY_COST_LINE_LABEL))
    {
        h.run(&["pane", "close", &p.id])?;
    }
    on_tab.retain(|p| p.label.as_deref() != Some(LEGACY_COST_LINE_LABEL));
    match plan_strip(&on_tab) {
        StripPlan::Ready => {
            let daemon = on_tab
                .iter()
                .find(|p| p.label.as_deref() == Some(DAEMON_LABEL))
                .context("the strip has no daemon pane")?;
            Ok((daemon.id.clone(), false))
        }
        StripPlan::AddColumns { have } => {
            add_columns(h, &have, o)?;
            let daemon = on_tab
                .iter()
                .find(|p| p.label.as_deref() == Some(DAEMON_LABEL))
                .context("the strip has no daemon pane")?;
            Ok((daemon.id.clone(), false))
        }
        StripPlan::Rebuild { seed, close } => rebuild_strip(h, &tab, seed, &close, o),
    }
}

/// Build the strip from `seed` once the panes in `close` are gone. `tab` is the `runs` tab
/// (herdr's `pane move` requires it).
fn rebuild_strip(
    h: &Herdr,
    tab: &str,
    seed: Seed,
    close: &[String],
    o: &StripOpts,
) -> Result<(String, bool)> {
    // The pane that becomes `runs`, and the daemon pane when it lives on.
    let (top, kept): (String, Option<String>) = match &seed {
        Seed::Own(p) => (p.clone(), None),
        Seed::SplitOff(p) => (split_pane(h, p, "right", 0.5, None)?, None),
        Seed::Daemon(d) => {
            for id in close {
                h.run(&["pane", "close", id])?;
            }
            // The daemon pane is alone in its tab now. A pane split off below it takes the
            // 80 % the run area needs; the daemon pane then moves below that one, into the
            // 20 % strip.
            let n = split_pane(h, d, "down", KEEP_RUNS_ROW, None)?;
            let keep = KEEP_RUNS_ROW.to_string();
            match h.run(&[
                "pane",
                "move",
                d,
                "--tab",
                tab,
                "--target-pane",
                &n,
                "--split",
                "down",
                "--ratio",
                &keep,
                "--no-focus",
            ]) {
                Ok(_) => (n, Some(d.clone())),
                Err(e) => {
                    // Not movable: the daemon restarts in a new pane.
                    eprintln!("b42: cannot move the daemon pane, restarting it: {e:#}");
                    h.run(&["pane", "close", d])?;
                    (n, None)
                }
            }
        }
    };
    if !matches!(seed, Seed::Daemon(_)) {
        for id in close {
            h.run(&["pane", "close", id])?;
        }
    }
    h.run(&["pane", "rename", &top, RUNS_PANE_LABEL])?;
    h.run(&["pane", "run", &top, &hint_command()])?;
    let (daemon, made) = match kept {
        Some(d) => (d, false),
        None => {
            let d = split_pane(h, &top, "down", KEEP_RUNS_ROW, None)?;
            h.run(&["pane", "rename", &d, DAEMON_LABEL])?;
            (d, true)
        }
    };
    let mut have = vec![None; STRIP.len()];
    have[0] = Some(daemon.clone());
    add_columns(h, &have, o)?;
    Ok((daemon, made))
}

/// Type the program of every strip pane that a herdr restart left as a plain shell: the hint in
/// the `runs` pane, the shell in `cli`, and any other column with a command. The daemon is the
/// caller's. Nothing is typed when herdr cannot say what runs in a pane, and nothing when the
/// owner's shell is `sh` itself (a plain shell cannot be told from the owner's). Returns the
/// labels started.
pub fn restart_strip(h: &Herdr, panes: &[Pane], o: &StripOpts) -> Result<Vec<&'static str>> {
    let mut want: Vec<(&'static str, String)> = vec![(RUNS_PANE_LABEL, hint_command())];
    let owner_is_sh = o.shell.file_name().is_some_and(|f| f == "sh");
    for col in &STRIP {
        if let Some(cmd) = column_command(col, o)
            && !(matches!(col.start, Start::Shell) && owner_is_sh)
        {
            want.push((col.label, cmd));
        }
    }
    let mut done = vec![];
    for (label, cmd) in want {
        let Some(p) = panes.iter().find(|p| p.label.as_deref() == Some(label)) else {
            continue;
        };
        if needs_start(h, &p.id, |_| false) {
            h.run(&["pane", "run", &p.id, &cmd])?;
            done.push(label);
        }
    }
    Ok(done)
}

/// The process is herdr's default shell, a plain non-login `sh` at its prompt: not a script and
/// not `sh -c`.
pub fn is_plain_shell(argv: &[String]) -> bool {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|f| f.to_string_lossy().trim_start_matches('-') == "sh")
        && argv[1..].iter().all(|a| a == "-i" || a == "-l")
}

/// The width and height of each pane in a `pane layout` answer.
/// Herdr 0.9.5 schema: `result.layout.panes[]` with `pane_id` and `rect{x,y,width,height}`.
pub fn parse_pane_sizes(json: &str) -> Result<Vec<(String, u64, u64)>> {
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
                r["width"].as_u64()?,
                r["height"].as_u64()?,
            ))
        })
        .collect())
}

/// The area (width x height) of each pane in a `pane layout` answer.
pub fn parse_pane_areas(json: &str) -> Result<Vec<(String, u64)>> {
    Ok(parse_pane_sizes(json)?
        .into_iter()
        .map(|(id, w, h)| (id, w * h))
        .collect())
}

/// The run pane that scores highest by `score(width, height)` (the first of equals), by
/// `pane layout`. When the layout cannot be read, the last run pane.
fn biggest_run_pane(h: &Herdr, run_panes: &[&Pane], score: fn(u64, u64) -> u64) -> Option<String> {
    let last = run_panes.last()?;
    let sizes = h
        .run(&["pane", "layout", "--pane", &last.id])
        .and_then(|out| parse_pane_sizes(&out))
        .unwrap_or_default();
    let best = run_panes
        .iter()
        .filter_map(|p| {
            sizes
                .iter()
                .find(|(id, ..)| *id == p.id)
                .map(|(_, w, h)| (p.id.clone(), score(*w, *h)))
        })
        .fold(None::<(String, u64)>, |best, cur| match best {
            Some(b) if b.1 >= cur.1 => Some(b),
            _ => Some(cur),
        });
    Some(best.map_or_else(|| last.id.clone(), |(id, _)| id))
}

/// The foreground processes of a `pane process-info` answer, each as words: `argv` when herdr
/// gives it, else `cmdline` split at spaces.
pub fn parse_foreground(json: &str) -> Result<Vec<Vec<String>>> {
    let v: Value = serde_json::from_str(json).context("pane process-info is not JSON")?;
    let procs = v["result"]["process_info"]["foreground_processes"]
        .as_array()
        .context("pane process-info has no foreground processes")?;
    Ok(procs
        .iter()
        .map(|p| {
            if let Some(a) = p["argv"].as_array() {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            } else {
                p["cmdline"]
                    .as_str()
                    .map(|c| c.split_whitespace().map(str::to_owned).collect())
                    .unwrap_or_default()
            }
        })
        .collect())
}

fn foreground(h: &Herdr, pane: &str) -> Result<Vec<Vec<String>>> {
    h.run(&["pane", "process-info", "--pane", pane])
        .and_then(|out| parse_foreground(&out))
}

/// Every foreground process is a plain shell: the pane waits at its prompt. A program that runs
/// a shell of its own (Claude Code's tool calls) is not that.
fn all_plain_shells(procs: &[Vec<String>]) -> bool {
    !procs.is_empty() && procs.iter().all(|argv| is_plain_shell(argv))
}

/// True when `b42` may type into `pane` to start what `runs` recognises: it does not run that,
/// and it is at a plain shell. When herdr cannot say, false: better nothing typed than a command
/// typed into the owner's program.
pub fn needs_start(h: &Herdr, pane: &str, runs: impl Fn(&[String]) -> bool) -> bool {
    foreground(h, pane)
        .is_ok_and(|procs| !procs.iter().any(|argv| runs(argv)) && all_plain_shells(&procs))
}

/// What a pane that should run the daemon holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holds {
    Daemon,
    PlainShell,
    /// Something else, as the command lines of its processes.
    Other(String),
}

/// herdr lists the pane with this `restore_error`, so it never gets a terminal (bug #242).
#[derive(Debug)]
pub struct Unrestored {
    pane: String,
    why: String,
}

impl std::fmt::Display for Unrestored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Unrestored { pane, why } = self;
        write!(
            f,
            "herdr could not restore pane {pane}: {why} herdr will not start that pane until \
             herdr is restarted with the directory present"
        )
    }
}

impl std::error::Error for Unrestored {}

/// Ask herdr what `pane` holds, again for a short while unless it is the daemon or a plain shell
/// (right after it starts, herdr cannot say). An error: it still cannot. Herdr can list restored
/// panes and yet answer `pane_not_found` for every call on them, for minutes (bug #196). A pane
/// herdr lists with a `restore_error` never answers: that fails at once (bug #242).
pub fn holds(h: &Herdr, pane: &str) -> Result<Holds> {
    let (times, pause) = h.asks;
    let mut asked = 1;
    loop {
        let answer = foreground(h, pane).map(|procs| {
            if procs.iter().any(|argv| is_daemon(argv)) {
                Holds::Daemon
            } else if all_plain_shells(&procs) {
                Holds::PlainShell
            } else {
                let lines: Vec<String> = procs.iter().map(|argv| argv.join(" ")).collect();
                Holds::Other(lines.join(", "))
            }
        });
        if answer.is_err()
            && asked == 1
            && let Some(why) = restore_error(h, pane)
        {
            let pane = pane.to_owned();
            return Err(Unrestored { pane, why }.into());
        }
        if matches!(answer, Ok(Holds::Daemon | Holds::PlainShell)) || asked >= times {
            return answer.with_context(|| {
                format!(
                    "herdr lists pane {pane} but cannot say what runs in it, after {times} tries"
                )
            });
        }
        asked += 1;
        std::thread::sleep(pause);
    }
}

/// The `restore_error` herdr lists `pane` with; `None` also when herdr cannot say.
fn restore_error(h: &Herdr, pane: &str) -> Option<String> {
    let panes = parse_panes(&h.run(&["pane", "list"]).ok()?).ok()?;
    panes.into_iter().find(|p| p.id == pane)?.restore_error
}

fn program_is(argv: &[String], name: &str) -> bool {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|f| f == name)
}

/// The process is the daemon, or the supervisor that runs it (which has no `b42d` child while
/// it pauses after a crash).
pub fn is_daemon(argv: &[String]) -> bool {
    program_is(argv, "b42d")
        || (program_is(argv, "b42") && argv.get(1).is_some_and(|a| a == "supervise"))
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
    Ok(sqlx::query_scalar(
        "select id from step_runs where status = 'running' \
             and story_id is null order by id",
    )
    .fetch_all(pool)
    .await?)
}

/// Running runs that are interactive (they have a Claude session id).
pub async fn interactive_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "select id from step_runs where status = 'running' and session_id is not null \
         and story_id is null order by id",
    )
    .fetch_all(pool)
    .await?)
}

/// Runs that ended less than 10 minutes ago (their panes stay for now).
pub async fn recent_runs(pool: &PgPool) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "select id from step_runs where status <> 'running' and ended_at is not null \
         and story_id is null and ended_at > now() - make_interval(mins => $1) order by id",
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
