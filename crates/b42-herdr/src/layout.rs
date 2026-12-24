//! The layout of the `board` tab (UI-board-in-herdr §2): the bureau42 panel
//! and the inbox on the left, the chat in the middle, the steps panel and the
//! daemon on the right. `b42 up` builds it once; every later `up` and every
//! daemon pass only starts again what a herdr restart left as a plain shell.
//! Panes are found by label, never by position.
//!
//! The `plan` tab (U9) sits beside it: the plan pane on the left, a chat on
//! the right. Zoom the plan pane (herdr's pane zoom) to hide the chat.

use crate::Herdr;
use crate::panes::{
    DAEMON_LABEL, Tab, WORKSPACE, list_panes, list_tabs, parse_created_tab, shell_quote,
    workspace_id,
};
use anyhow::{Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The tab that holds the layout: tab 1 of the `bureau` workspace.
pub const TAB_LABEL: &str = "board";
pub const BOARD_LABEL: &str = "board";
pub const INBOX_LABEL: &str = "inbox";
pub const CHAT_LABEL: &str = "chat";
pub const STEPS_LABEL: &str = "steps";
/// The plan tab (U9) and its two panes. The chat's label differs from the
/// board's `chat`: panes are found by label across the whole workspace.
pub const PLAN_TAB: &str = "plan";
pub const PLAN_LABEL: &str = "plan";
pub const PLAN_CHAT_LABEL: &str = "plan-chat";

/// Share of the pane that is split which the old pane keeps, per split.
/// herdr 0.9.5's `--ratio` is the share the original pane keeps (seen live on
/// 2026-12-24: 0.25 left the board 47 of 187 columns). The column shares are
/// tuned with the look test (`crates/b42-board/tests/look`) toward the click
/// dummy: left 0.32 and middle 0.71 give its columns (56 | 85 | 34 of 176).
pub const KEEP_LEFT_COLUMN: f32 = 0.32;
pub const KEEP_MIDDLE_COLUMN: f32 = 0.71;
pub const KEEP_STEPS_ROW: f32 = 0.6;
pub const KEEP_BOARD_ROW: f32 = 0.5;
/// The plan pane keeps 60 %, the chat takes about 40 % (`ASSUMPTION`, as the
/// ratios above).
pub const KEEP_PLAN_COLUMN: f32 = 0.6;

/// What the layout needs to know.
#[derive(Debug, Clone)]
pub struct Opts {
    /// The `b42` the panes run.
    pub b42: PathBuf,
    /// bureau42's checkout: the chat's working directory.
    pub repo: PathBuf,
}

/// bureau42's checkout. ASSUMPTION: `$B42_REPO_DIR` when set; else the
/// nearest folder above the running `b42` (or `b42d`) that has a `.git`
/// (`target/debug/b42` lies inside the checkout); else the same search from
/// the working directory; else the home directory.
pub fn repo_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("B42_REPO_DIR").filter(|d| !d.is_empty()) {
        return d.into();
    }
    let up = |p: PathBuf| {
        p.ancestors()
            .find(|a| a.join(".git").exists())
            .map(Path::to_path_buf)
    };
    std::env::current_exe()
        .ok()
        .and_then(up)
        .or_else(|| std::env::current_dir().ok().and_then(up))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| ".".into())
}

/// A pane of the layout: its label and what runs in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Board,
    Inbox,
    Steps,
    Chat,
    Plan,
    PlanChat,
}

/// The panes of the `board` tab.
pub const KINDS: [Kind; 4] = [Kind::Board, Kind::Inbox, Kind::Steps, Kind::Chat];
/// The panes of the `plan` tab.
pub const PLAN_KINDS: [Kind; 2] = [Kind::Plan, Kind::PlanChat];

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Board => BOARD_LABEL,
            Kind::Inbox => INBOX_LABEL,
            Kind::Steps => STEPS_LABEL,
            Kind::Chat => CHAT_LABEL,
            Kind::Plan => PLAN_LABEL,
            Kind::PlanChat => PLAN_CHAT_LABEL,
        }
    }

    /// The `b42` subcommand, or `None` for the chat.
    fn sub(self) -> Option<&'static str> {
        match self {
            Kind::Board => Some("board"),
            Kind::Inbox => Some("inbox"),
            Kind::Steps => Some("steps"),
            Kind::Plan => Some("plan"),
            Kind::Chat | Kind::PlanChat => None,
        }
    }

    /// The command typed into the pane; `None` when there is nothing to run
    /// (no `claude` on `PATH`: the chat stays a shell).
    pub fn command(self, o: &Opts) -> Option<String> {
        match self.sub() {
            Some(s) => Some(format!("{} {s}", shell_quote(&o.b42.display().to_string()))),
            None => on_path("claude").then(|| "claude".to_owned()),
        }
    }

    /// The process (its words: program, arguments) is what the pane should run.
    pub fn is_running(self, words: &[String]) -> bool {
        let prog = |w: &str| Path::new(w).file_name().is_some_and(|f| f == program(self));
        match self.sub() {
            Some(s) => {
                words.first().is_some_and(|w| prog(w))
                    && words.get(1).map(String::as_str) == Some(s)
            }
            // `claude` may run as `node …/claude`.
            None => words.iter().take(2).any(|w| prog(w)),
        }
    }
}

fn program(k: Kind) -> &'static str {
    if matches!(k, Kind::Chat | Kind::PlanChat) {
        "claude"
    } else {
        "b42"
    }
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// The foreground processes of a `pane process-info` answer, each as words:
/// `argv` when herdr gives it, else `cmdline` split at spaces.
pub fn parse_processes(json: &str) -> Result<Vec<Vec<String>>> {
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

/// True when `pane` runs what `kind` should. When herdr cannot say, true:
/// better no second start than a doubled one.
fn pane_runs(h: &Herdr, pane: &str, kind: Kind) -> bool {
    match h
        .run(&["pane", "process-info", "--pane", pane])
        .and_then(|out| parse_processes(&out))
    {
        Ok(procs) => procs.iter().any(|w| kind.is_running(w)),
        Err(_) => true,
    }
}

fn split(h: &Herdr, pane: &str, dir: &str, keep: f32, cwd: Option<&Path>) -> Result<String> {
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

/// Rename tab 1 of workspace `ws` to `board`; false when it already is.
fn rename_tab(h: &Herdr, ws: &str) -> Result<bool> {
    let v: Value =
        serde_json::from_str(&h.run(&["tab", "list"])?).context("tab list is not JSON")?;
    let tab = v["result"]["tabs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["workspace_id"].as_str() == Some(ws) && t["number"].as_i64() == Some(1));
    let Some(tab) = tab else { return Ok(false) };
    if tab["label"].as_str() == Some(TAB_LABEL) {
        return Ok(false);
    }
    let id = tab["tab_id"].as_str().context("tab list has no tab id")?;
    h.run(&["tab", "rename", id, TAB_LABEL])?;
    Ok(true)
}

/// Build the layout in the tab of `seed`, a pane that is alone in its tab
/// (it becomes the bureau42 panel), and start the programs. The daemon pane
/// is `daemon` when given (it stays where it is); else a new pane at the
/// bottom right, whose id is returned for the caller to start the daemon in.
///
/// Splits, in this order: seed right (the left column keeps
/// `KEEP_LEFT_COLUMN`; the new pane is the chat, in the checkout), chat right
/// (the new pane is the steps panel), steps down (the daemon pane), seed down
/// (the inbox).
pub fn build(h: &Herdr, ws: &str, seed: &str, daemon: Option<&str>, o: &Opts) -> Result<String> {
    let chat = split(h, seed, "right", KEEP_LEFT_COLUMN, Some(&o.repo))?;
    let steps = split(h, &chat, "right", KEEP_MIDDLE_COLUMN, None)?;
    let daemon = match daemon {
        Some(d) => d.to_owned(),
        None => split(h, &steps, "down", KEEP_STEPS_ROW, None)?,
    };
    let inbox = split(h, seed, "down", KEEP_BOARD_ROW, None)?;
    for (pane, kind) in [
        (seed, Kind::Board),
        (inbox.as_str(), Kind::Inbox),
        (chat.as_str(), Kind::Chat),
        (steps.as_str(), Kind::Steps),
    ] {
        h.run(&["pane", "rename", pane, kind.label()])?;
        if let Some(cmd) = kind.command(o) {
            h.run(&["pane", "run", pane, &cmd])?;
        }
    }
    rename_tab(h, ws)?;
    plan_tab_best_effort(h, ws, o);
    Ok(daemon)
}

/// The `plan` tab: created when neither its panes nor a tab of that name
/// exist (a tab or pane the owner closed stays closed). The tab's own first
/// pane becomes the plan pane; the chat is split off to its right, in the
/// checkout. Returns whether it was created.
pub fn ensure_plan_tab(h: &Herdr, ws: &str, o: &Opts) -> Result<bool> {
    let panes = list_panes(h, ws)?;
    if panes
        .iter()
        .any(|p| matches!(p.label.as_deref(), Some(PLAN_LABEL) | Some(PLAN_CHAT_LABEL)))
    {
        return Ok(false);
    }
    let tabs = list_tabs(h)?;
    let on_ws = |t: &&Tab| t.workspace_id.as_deref() == Some(ws);
    if tabs
        .iter()
        .filter(on_ws)
        .any(|t| t.label.as_deref() == Some(PLAN_TAB))
    {
        return Ok(false);
    }
    let out = h.run(&[
        "tab",
        "create",
        "--workspace",
        ws,
        "--label",
        PLAN_TAB,
        "--no-focus",
    ])?;
    let tab = match parse_created_tab(&out) {
        Some(id) => id,
        None => list_tabs(h)?
            .into_iter()
            .find(|t| t.workspace_id.as_deref() == Some(ws) && t.label.as_deref() == Some(PLAN_TAB))
            .map(|t| t.id)
            .context("tab create made no `plan` tab")?,
    };
    // The new tab has one pane of its own.
    let first = list_panes(h, ws)?
        .into_iter()
        .find(|p| p.tab_id.as_deref() == Some(tab.as_str()))
        .context("the plan tab has no pane")?;
    let chat = split(h, &first.id, "right", KEEP_PLAN_COLUMN, Some(&o.repo))?;
    for (pane, kind) in [
        (first.id.as_str(), Kind::Plan),
        (chat.as_str(), Kind::PlanChat),
    ] {
        h.run(&["pane", "rename", pane, kind.label()])?;
        if let Some(cmd) = kind.command(o) {
            h.run(&["pane", "run", pane, &cmd])?;
        }
    }
    Ok(true)
}

/// The plan tab must not take the board layout down with it.
fn plan_tab_best_effort(h: &Herdr, ws: &str, o: &Opts) {
    if let Err(e) = ensure_plan_tab(h, ws, o) {
        eprintln!("b42: plan tab: {e:#}");
    }
}

/// What a pass did: the labels of the panes started again.
pub type Restarted = Vec<&'static str>;

/// Start again the program of every layout pane that is a plain shell now,
/// and name the tab. Creates no pane: a pane the owner closed stays closed.
/// `Ok(vec![])` when the instance is not running or has no `bureau`
/// workspace. Cost: one `workspace list`, one `pane list`, one `tab list`,
/// and one `process-info` per layout pane.
pub fn ensure(h: &Herdr, o: &Opts) -> Result<Restarted> {
    if !h.running() {
        return Ok(vec![]);
    }
    let Some(ws) = workspace_id(h, WORKSPACE)? else {
        return Ok(vec![]);
    };
    ensure_in(h, &ws, o)
}

/// [`ensure`] in workspace `ws`.
pub fn ensure_in(h: &Herdr, ws: &str, o: &Opts) -> Result<Restarted> {
    let panes = list_panes(h, ws)?;
    let mut done = vec![];
    for kind in KINDS.into_iter().chain(PLAN_KINDS) {
        let Some(p) = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(kind.label()))
        else {
            continue;
        };
        if pane_runs(h, &p.id, kind) {
            continue;
        }
        if let Some(cmd) = kind.command(o) {
            h.run(&["pane", "run", &p.id, &cmd])?;
            done.push(kind.label());
        }
    }
    if panes
        .iter()
        .any(|p| p.label.as_deref() == Some(BOARD_LABEL))
    {
        rename_tab(h, ws)?;
        // A workspace built before U9 gets its plan tab on the next `up`.
        if ensure_plan_tab(h, ws, o)? {
            done.extend(PLAN_KINDS.iter().map(|k| k.label()));
        }
    }
    Ok(done)
}

/// What `b42 up` does for an existing workspace: build the layout when it has
/// no `board` pane (around the existing daemon pane, which stays where it is
/// and so ends up on the left), else [`ensure_in`].
pub fn up_existing(h: &Herdr, ws: &str, o: &Opts) -> Result<Restarted> {
    let panes = list_panes(h, ws)?;
    if panes
        .iter()
        .any(|p| p.label.as_deref() == Some(BOARD_LABEL))
    {
        return ensure_in(h, ws, o);
    }
    let daemon = panes
        .iter()
        .find(|p| p.label.as_deref() == Some(DAEMON_LABEL));
    let Some(daemon) = daemon else {
        return Ok(vec![]);
    };
    // The daemon pane is the seed's neighbour: split it, the new pane is the
    // bureau42 panel and the daemon keeps its place.
    let seed = split(h, &daemon.id, "right", KEEP_LEFT_COLUMN, None)?;
    build(h, ws, &seed, Some(&daemon.id), o)?;
    Ok(KINDS.iter().chain(&PLAN_KINDS).map(|k| k.label()).collect())
}
