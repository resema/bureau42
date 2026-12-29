//! The layout of the `board` tab (UI-board-in-herdr §2): the bureau42 panel
//! and the inbox on the left, the chat in the middle, the steps panel and the
//! PRs pane on the right. The daemon is not on this tab: it has its own `daemon` pane in the
//! strip along the bottom of the `runs` tab, beside a `cli` shell (SYS-33, SYS-46,
//! `panes::ensure_strip`). `b42 up` builds it once; every later `up` and every
//! daemon pass only starts again what a herdr restart left as a plain shell.
//! Panes are found by label, never by position.
//!
//! The `plan` tab (U9) sits beside it: the plan pane on the left, a chat on
//! the right. Zoom the plan pane (herdr's pane zoom) to hide the chat.
//!
//! The `data` tab (SYS-45) comes after it: the cost pane on the left, the DB pane on the right.

use crate::Herdr;
use crate::panes::{
    Column, KEEP_HINT_ROW, KEEP_RUNS_ROW, LEGACY_DAEMON_LABEL, Pane, RUNS_PANE_LABEL, RUNS_TAB,
    STRIP, StripOpts, Tab, WORKSPACE, ensure_strip, list_panes, list_tabs, parse_created_tab,
    restart_strip, shell_quote, strip_keep, user_shell, workspace_id,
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
/// The PRs pane (SYS-33): where the daemon pane was before.
pub const PRS_LABEL: &str = "prs";
/// The plan tab (U9) and its two panes. The chat's label differs from the
/// board's `chat`: panes are found by label across the whole workspace.
pub const PLAN_TAB: &str = "plan";
pub const PLAN_LABEL: &str = "roadmap";
pub const PLAN_SELECTED_LABEL: &str = "plan-selected";
/// The label of the plan pane before the roadmap, which `b42 up` replaces.
const OLD_PLAN_LABEL: &str = "plan";
pub const PLAN_CHAT_LABEL: &str = "plan-chat";
/// The data tab (SYS-45) and its two panes: the cost pane on the left, the DB pane on the right.
pub const DATA_TAB: &str = "data";
pub const COST_LABEL: &str = "cost";
pub const DB_LABEL: &str = "db";

/// Share of the pane that is split which the old pane keeps, per split.
/// herdr 0.9.5's `--ratio` is the share the original pane keeps (seen live on
/// 2026-12-24: 0.25 left the board 47 of 187 columns). The column shares are
/// tuned with the look test (`crates/b42-board/tests/look`) toward the click
/// dummy: left 0.32 and middle 0.71 give its columns (56 | 85 | 34 of 176).
pub const KEEP_LEFT_COLUMN: f32 = 0.32;
pub const KEEP_MIDDLE_COLUMN: f32 = 0.71;
pub const KEEP_STEPS_ROW: f32 = 0.6;
pub const KEEP_BOARD_ROW: f32 = 0.5;
/// The roadmap keeps 72 % of the Plan tab's height; below it the selected
/// feature keeps 60 % of the width, the chat takes the rest.
pub const KEEP_ROADMAP_ROW: f32 = 0.72;
pub const KEEP_SELECTED_COLUMN: f32 = 0.6;
/// The cost pane keeps 65 %, the DB pane takes about 35 % (`ASSUMPTION`, as the ratios above).
pub const KEEP_COST_COLUMN: f32 = 0.65;

/// What the layout needs to know.
#[derive(Debug, Clone)]
pub struct Opts {
    /// The `b42` the panes run.
    pub b42: PathBuf,
    /// bureau42's checkout: the chat's working directory.
    pub repo: PathBuf,
}

impl Opts {
    /// What the strip of the `runs` tab needs: the owner's shell is read from `$SHELL`.
    pub fn strip(&self) -> StripOpts {
        StripOpts {
            b42: self.b42.clone(),
            repo: self.repo.clone(),
            shell: user_shell(),
        }
    }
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

/// What the plan chat is told (ADR-0029 point 5). One line: it is typed into a pane.
const PLAN_CHAT_PROMPT: &str = concat!(
    "You are the planning chat of bureau42. The planning commands are: ",
    "b42 feature list (show the plan); ",
    "b42 feature earlier F<n> and b42 feature later F<n> (reorder next); ",
    "b42 feature park F<n> (from next to later); ",
    "b42 feature release F<n> (from later to next); ",
    "b42 feature \"<text>\" --milestone M<n> (a new idea in a milestone); ",
    "b42 milestone new \"<name>\" \"<demo>\"; ",
    "b42 milestone add M<n> F<n>; ",
    "b42 milestone move M<n> F<n>; ",
    "b42 milestone remove F<n>. ",
    "b42 feature list only reads. Every other command here changes something: ",
    "say which one you would run, and run it only after the owner says yes.",
);

/// The whole command typed into `plan-chat` (ADR-0029 point 5). `ASSUMPTION`: the flag.
pub fn plan_chat_command() -> String {
    format!(
        "claude --append-system-prompt {}",
        shell_quote(PLAN_CHAT_PROMPT)
    )
}

/// A pane of the layout: its label and what runs in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Board,
    Inbox,
    Steps,
    Chat,
    Prs,
    Plan,
    PlanSelected,
    PlanChat,
    Cost,
    Db,
}

/// The panes of the `board` tab.
pub const KINDS: [Kind; 5] = [Kind::Board, Kind::Inbox, Kind::Steps, Kind::Chat, Kind::Prs];
/// The panes of the `plan` tab.
pub const PLAN_KINDS: [Kind; 3] = [Kind::Plan, Kind::PlanSelected, Kind::PlanChat];
/// The panes of the `data` tab.
pub const DATA_KINDS: [Kind; 2] = [Kind::Cost, Kind::Db];

/// Which way a split cuts: `Right` puts the new pane to the right of the old one, `Down` below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Right,
    Down,
}

impl Dir {
    fn as_str(self) -> &'static str {
        match self {
            Dir::Right => "right",
            Dir::Down => "down",
        }
    }
}

/// What sits in a leaf of a tab's split tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    /// A pane that runs a [`Kind`].
    Kind(Kind),
    /// The `runs` pane at the top of the `runs` tab (`panes::RUNS_PANE_LABEL`): a hint that
    /// holds the place the run panes split off.
    Hint,
    /// A column of the strip along the bottom of the `runs` tab (`panes::STRIP`, made by
    /// `panes::ensure_strip`), by its label: `daemon`, `cli`.
    Strip(&'static str),
    /// The room the run panes share (`panes::ensure_run_panes`): they are made while runs
    /// exist, so the layout can only reserve the area.
    Runs,
    /// The `rail` pane of a feature workspace (`feature_ws`): `b42 feature <n>`.
    FeatureRail,
    /// The `spec` pane of a feature workspace: `b42 feature <n> --spec`.
    FeatureSpec,
    /// A pane that exists only in a demo layout (a run pane of the feature workspace, by its
    /// label): a frame, no content of ours.
    Demo(&'static str),
}

impl Leaf {
    /// The pane label (`Runs`: the name of the area).
    pub fn label(self) -> &'static str {
        match self {
            Leaf::Kind(k) => k.label(),
            Leaf::Hint => RUNS_PANE_LABEL,
            Leaf::Strip(label) => label,
            Leaf::Runs => "run panes",
            Leaf::FeatureRail => crate::feature_ws::RAIL_LABEL,
            Leaf::FeatureSpec => crate::feature_ws::SPEC_LABEL,
            Leaf::Demo(label) => label,
        }
    }

    /// The `b42` subcommand whose `--demo` data fills the pane; `None` when its content is not
    /// ours (a chat, the strip, the run panes).
    pub fn demo_sub(self) -> Option<&'static str> {
        match self {
            Leaf::Kind(k) => k.sub(),
            Leaf::FeatureRail => Some("feature"),
            Leaf::FeatureSpec => Some("feature-spec"),
            Leaf::Hint | Leaf::Strip(_) | Leaf::Runs | Leaf::Demo(_) => None,
        }
    }
}

/// The split tree of a tab. `Split` cuts the room of its first child: the first child keeps
/// `keep` of it, the second takes the rest. herdr 0.9.5's `--ratio` is that same share.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Leaf(Leaf),
    Split {
        dir: Dir,
        keep: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

fn pane(k: Kind) -> Node {
    Node::Leaf(Leaf::Kind(k))
}

fn cut(dir: Dir, keep: f32, first: Node, second: Node) -> Node {
    Node::Split {
        dir,
        keep,
        first: Box::new(first),
        second: Box::new(second),
    }
}

impl Node {
    /// The leftmost, topmost leaf: the pane that exists before the splits.
    pub fn first_leaf(&self) -> Leaf {
        match self {
            Node::Leaf(l) => *l,
            Node::Split { first, .. } => first.first_leaf(),
        }
    }

    /// Every leaf, depth first, first child first.
    pub fn leaves(&self) -> Vec<Leaf> {
        match self {
            Node::Leaf(l) => vec![*l],
            Node::Split { first, second, .. } => {
                let mut v = first.leaves();
                v.extend(second.leaves());
                v
            }
        }
    }
}

/// A tab of the layout: its label and the split tree of its panes.
#[derive(Debug, Clone, PartialEq)]
pub struct TabLayout {
    pub tab: &'static str,
    pub root: Node,
}

/// The `board` tab: bureau42 and the inbox left, the chat in the middle, the steps and the PRs
/// right. Left and middle column shares are `KEEP_LEFT_COLUMN` and `KEEP_MIDDLE_COLUMN`.
pub fn board_layout() -> TabLayout {
    let left = cut(
        Dir::Down,
        KEEP_BOARD_ROW,
        pane(Kind::Board),
        pane(Kind::Inbox),
    );
    let right = cut(
        Dir::Down,
        KEEP_STEPS_ROW,
        pane(Kind::Steps),
        pane(Kind::Prs),
    );
    TabLayout {
        tab: TAB_LABEL,
        root: cut(
            Dir::Right,
            KEEP_LEFT_COLUMN,
            left,
            cut(Dir::Right, KEEP_MIDDLE_COLUMN, pane(Kind::Chat), right),
        ),
    }
}

/// The strip's columns as a split tree, left to right: each keeps `panes::strip_keep` of the
/// room of itself and the columns after it.
fn strip_node(cols: &[Column]) -> Node {
    let leaf = |c: &Column| Node::Leaf(Leaf::Strip(c.label));
    let last = cols.len() - 1;
    (0..last).rev().fold(leaf(&cols[last]), |rest, i| {
        cut(Dir::Right, strip_keep(cols, i), leaf(&cols[i]), rest)
    })
}

/// The `runs` tab (SYS-46): above, the `runs` pane (a hint, `KEEP_HINT_ROW` of the area) with
/// the run panes below it; along the bottom a strip of 20 % (`KEEP_RUNS_ROW` is what the area
/// above keeps), split into the columns of `panes::STRIP`: `daemon`, `cli`. The run panes stand side
/// by side in herdr (`panes::ensure_run_panes_for`); the layout reserves one area. The first run pane
/// is split off the `runs` pane that way.
pub fn runs_layout() -> TabLayout {
    TabLayout {
        tab: RUNS_TAB,
        root: cut(
            Dir::Down,
            KEEP_RUNS_ROW,
            cut(
                Dir::Down,
                KEEP_HINT_ROW,
                Node::Leaf(Leaf::Hint),
                Node::Leaf(Leaf::Runs),
            ),
            strip_node(&STRIP),
        ),
    }
}

/// The `plan` tab: the roadmap, below it the selected feature and the chat.
pub fn plan_layout() -> TabLayout {
    let below = cut(
        Dir::Right,
        KEEP_SELECTED_COLUMN,
        pane(Kind::PlanSelected),
        pane(Kind::PlanChat),
    );
    TabLayout {
        tab: PLAN_TAB,
        root: cut(Dir::Down, KEEP_ROADMAP_ROW, pane(Kind::Plan), below),
    }
}

/// The `data` tab (SYS-45): the cost pane and the DB pane.
pub fn data_layout() -> TabLayout {
    TabLayout {
        tab: DATA_TAB,
        root: cut(
            Dir::Right,
            KEEP_COST_COLUMN,
            pane(Kind::Cost),
            pane(Kind::Db),
        ),
    }
}

/// The tab of a feature workspace (G3 B4, SYS-42), as `feature_ws::open_workspace` builds it
/// with two runs open: `rail` | the runs side by side (the first keeps `KEEP_FIRST_RUN_COLUMN`)
/// | `spec`. Not in [`tabs`]: it is a tab of another workspace. The look test draws it.
pub fn feature_layout() -> TabLayout {
    use crate::feature_ws::{KEEP_RAIL, KEEP_RUNS};
    TabLayout {
        tab: "feature",
        root: cut(
            Dir::Right,
            KEEP_RAIL,
            Node::Leaf(Leaf::FeatureRail),
            cut(
                Dir::Right,
                KEEP_RUNS,
                cut(
                    Dir::Right,
                    crate::panes::KEEP_FIRST_RUN_COLUMN,
                    Node::Leaf(Leaf::Demo("run-51")),
                    Node::Leaf(Leaf::Demo("run-50")),
                ),
                Node::Leaf(Leaf::FeatureSpec),
            ),
        ),
    }
}

/// Every tab of the layout, in tab order. A new tab or pane added here (and to the builders
/// above) joins the look test without an edit there.
pub fn tabs() -> Vec<TabLayout> {
    vec![board_layout(), runs_layout(), plan_layout(), data_layout()]
}

/// A rectangle in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

/// Where each leaf of `node` lies in `area`. Pure: the kept share is rounded to the nearest
/// cell. `ASSUMPTION`: herdr rounds the same way.
pub fn place(node: &Node, area: Area) -> Vec<(Leaf, Area)> {
    match node {
        Node::Leaf(l) => vec![(*l, area)],
        Node::Split {
            dir,
            keep,
            first,
            second,
        } => {
            let (a, b) = match dir {
                Dir::Right => {
                    let k = (f32::from(area.w) * keep).round() as u16;
                    (
                        Area { w: k, ..area },
                        Area {
                            x: area.x + k,
                            w: area.w - k,
                            ..area
                        },
                    )
                }
                Dir::Down => {
                    let k = (f32::from(area.h) * keep).round() as u16;
                    (
                        Area { h: k, ..area },
                        Area {
                            y: area.y + k,
                            h: area.h - k,
                            ..area
                        },
                    )
                }
            };
            let mut v = place(first, a);
            v.extend(place(second, b));
            v
        }
    }
}

/// Make the splits of `node` in herdr, starting from `seed`, the pane that holds the first
/// leaf. Returns each leaf's pane id. A split whose new pane starts with a chat gets the
/// checkout as working directory.
fn realize(
    h: &Herdr,
    node: &Node,
    seed: &str,
    o: &Opts,
    out: &mut Vec<(String, Leaf)>,
) -> Result<()> {
    match node {
        Node::Leaf(l) => out.push((seed.to_owned(), *l)),
        Node::Split {
            dir,
            keep,
            first,
            second,
        } => {
            let cwd = matches!(second.first_leaf(), Leaf::Kind(Kind::Chat | Kind::PlanChat))
                .then_some(o.repo.as_path());
            let new = split(h, seed, dir.as_str(), *keep, cwd)?;
            // The new pane's subtree is split first (the order `b42 up` always made its splits
            // in); the leaves still come out in tree order.
            let mut later = vec![];
            realize(h, second, &new, o, &mut later)?;
            realize(h, first, seed, o, out)?;
            out.extend(later);
        }
    }
    Ok(())
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Board => BOARD_LABEL,
            Kind::Inbox => INBOX_LABEL,
            Kind::Steps => STEPS_LABEL,
            Kind::Chat => CHAT_LABEL,
            Kind::Prs => PRS_LABEL,
            Kind::Plan => PLAN_LABEL,
            Kind::PlanSelected => PLAN_SELECTED_LABEL,
            Kind::PlanChat => PLAN_CHAT_LABEL,
            Kind::Cost => COST_LABEL,
            Kind::Db => DB_LABEL,
        }
    }

    /// The `b42` subcommand, or `None` for the chat.
    fn sub(self) -> Option<&'static str> {
        match self {
            Kind::Board => Some("board"),
            Kind::Inbox => Some("inbox"),
            Kind::Steps => Some("steps"),
            Kind::Prs => Some("prs"),
            Kind::Plan => Some("plan"),
            Kind::PlanSelected => Some("plan-selected"),
            Kind::Cost => Some("cost"),
            Kind::Db => Some("db"),
            Kind::Chat | Kind::PlanChat => None,
        }
    }

    /// The command typed into the pane; `None` when there is nothing to run
    /// (no `claude` on `PATH`: the chat stays a shell).
    pub fn command(self, o: &Opts) -> Option<String> {
        match self.sub() {
            Some(s) => Some(format!("{} {s}", shell_quote(&o.b42.display().to_string()))),
            None => on_path("claude").then(|| match self {
                Kind::PlanChat => plan_chat_command(),
                _ => "claude".to_owned(),
            }),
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

/// Make the splits of a tab from `seed`, then name and start every pane that runs a program.
fn start_leaves(h: &Herdr, root: &Node, seed: &str, o: &Opts) -> Result<()> {
    let mut leaves = vec![];
    realize(h, root, seed, o, &mut leaves)?;
    for (pane, leaf) in leaves {
        let Leaf::Kind(kind) = leaf else { continue };
        h.run(&["pane", "rename", &pane, kind.label()])?;
        if let Some(cmd) = kind.command(o) {
            h.run(&["pane", "run", &pane, &cmd])?;
        }
    }
    Ok(())
}

/// Build the layout in the tab of `seed`, a pane that is alone in its tab
/// (it becomes the bureau42 panel), and start the programs.
///
/// The splits are those of [`board_layout`]: the seed splits right (the left column keeps
/// `KEEP_LEFT_COLUMN`; the new pane is the chat column, in the checkout), then each side is
/// split by its own subtree.
///
/// Then the strip of the `runs` tab is made (`panes::ensure_strip`: the `runs` pane, `daemon`,
/// `cli`), before the `plan` tab, so the tabs read `board`, `runs`, `plan`. The daemon pane's id is returned (the caller starts the daemon in it), or `None`
/// when it could not be made.
pub fn build(h: &Herdr, ws: &str, seed: &str, o: &Opts) -> Result<Option<String>> {
    start_leaves(h, &board_layout().root, seed, o)?;
    rename_tab(h, ws)?;
    let daemon = match ensure_strip(h, ws, &o.strip()) {
        Ok((pane, _)) => Some(pane),
        Err(e) => {
            eprintln!("b42: runs strip: {e:#}");
            None
        }
    };
    plan_tab_best_effort(h, ws, o);
    data_tab_best_effort(h, ws, o);
    order_tabs(h, ws);
    Ok(daemon)
}

/// The `plan` tab: created when neither its panes nor a tab of that name
/// exist (a tab or pane the owner closed stays closed). The tab's own first
/// pane becomes the roadmap; the other panes are split off it
/// ([`plan_layout`]), the chat in the checkout. Returns whether it was created.
pub fn ensure_plan_tab(h: &Herdr, ws: &str, o: &Opts) -> Result<bool> {
    let panes = list_panes(h, ws)?;
    if panes.iter().any(|p| {
        PLAN_KINDS
            .iter()
            .any(|k| p.label.as_deref() == Some(k.label()))
    }) {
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
    start_leaves(h, &plan_layout().root, &first.id, o)?;
    Ok(true)
}

/// The order of the tabs (UI spec section 1): `board`, `runs`, `plan`, `data`; tabs the owner
/// added stay after them. `tabs` is the workspace's tabs, `(id, label)`, in their order now.
/// Returns the moves `(tab id, insert index)` to make, in order.
pub fn tab_moves(tabs: &[(String, String)]) -> Vec<(String, usize)> {
    let mut cur: Vec<&str> = tabs.iter().map(|t| t.0.as_str()).collect();
    let mut moves = vec![];
    let want = [TAB_LABEL, RUNS_TAB, PLAN_TAB, DATA_TAB];
    let ids = want
        .iter()
        .filter_map(|l| tabs.iter().find(|t| t.1 == *l))
        .map(|t| t.0.as_str());
    for (i, id) in ids.enumerate() {
        if cur[i] != id {
            cur.retain(|c| *c != id);
            cur.insert(i, id);
            moves.push((id.to_owned(), i));
        }
    }
    moves
}

/// Put the tabs of `ws` in the order of [`tab_moves`]. herdr's CLI cannot move a tab; the API
/// socket can (`tab.move`). Tab numbers stay as herdr gave them. Best effort: a failure is
/// printed, never raised.
pub fn order_tabs(h: &Herdr, ws: &str) {
    let go = || -> Result<()> {
        let tabs: Vec<(String, String)> = list_tabs(h)?
            .into_iter()
            .filter(|t| t.workspace_id.as_deref() == Some(ws))
            .filter_map(|t| Some((t.id, t.label?)))
            .collect();
        for (id, at) in tab_moves(&tabs) {
            h.call(
                "tab.move",
                serde_json::json!({"tab_id": id, "insert_index": at}),
            )?;
        }
        Ok(())
    };
    if let Err(e) = go() {
        eprintln!("b42: tab order: {e:#}");
    }
}

/// The plan tab must not take the board layout down with it.
fn plan_tab_best_effort(h: &Herdr, ws: &str, o: &Opts) {
    if let Err(e) = ensure_plan_tab(h, ws, o) {
        eprintln!("b42: plan tab: {e:#}");
    }
}

/// The `data` tab (SYS-45), made like the plan tab: when neither its panes nor a tab of that
/// name exist (a closed tab or pane stays closed). The tab's own first pane becomes the cost pane;
/// the DB pane is split off to its right ([`data_layout`]). Returns whether it was created.
pub fn ensure_data_tab(h: &Herdr, ws: &str, o: &Opts) -> Result<bool> {
    let panes = list_panes(h, ws)?;
    if panes
        .iter()
        .any(|p| matches!(p.label.as_deref(), Some(COST_LABEL) | Some(DB_LABEL)))
    {
        return Ok(false);
    }
    let tabs = list_tabs(h)?;
    let on_ws = |t: &&Tab| t.workspace_id.as_deref() == Some(ws);
    if tabs
        .iter()
        .filter(on_ws)
        .any(|t| t.label.as_deref() == Some(DATA_TAB))
    {
        return Ok(false);
    }
    let out = h.run(&[
        "tab",
        "create",
        "--workspace",
        ws,
        "--label",
        DATA_TAB,
        "--no-focus",
    ])?;
    let tab = match parse_created_tab(&out) {
        Some(id) => id,
        None => list_tabs(h)?
            .into_iter()
            .find(|t| t.workspace_id.as_deref() == Some(ws) && t.label.as_deref() == Some(DATA_TAB))
            .map(|t| t.id)
            .context("tab create made no `data` tab")?,
    };
    // The new tab has one pane of its own.
    let first = list_panes(h, ws)?
        .into_iter()
        .find(|p| p.tab_id.as_deref() == Some(tab.as_str()))
        .context("the data tab has no pane")?;
    start_leaves(h, &data_layout().root, &first.id, o)?;
    Ok(true)
}

/// The data tab must not take the board layout down with it.
fn data_tab_best_effort(h: &Herdr, ws: &str, o: &Opts) {
    if let Err(e) = ensure_data_tab(h, ws, o) {
        eprintln!("b42: data tab: {e:#}");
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
    for kind in KINDS.into_iter().chain(PLAN_KINDS).chain(DATA_KINDS) {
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
    // The strip of the `runs` tab: the hint and the shell, typed in again after a herdr restart.
    done.extend(restart_strip(h, &panes, &o.strip())?);
    if panes
        .iter()
        .any(|p| p.label.as_deref() == Some(BOARD_LABEL))
    {
        rename_tab(h, ws)?;
        // A workspace built before U9 gets its plan tab on the next `up`.
        if ensure_plan_tab(h, ws, o)? {
            done.extend(PLAN_KINDS.iter().map(|k| k.label()));
        }
        // The same for the data tab (SYS-45).
        if ensure_data_tab(h, ws, o)? {
            done.extend(DATA_KINDS.iter().map(|k| k.label()));
        }
    }
    Ok(done)
}

/// What `b42 up` must do about a daemon pane that still sits in the board layout (SYS-33). Pure:
/// it only looks at the pane list. The daemon now runs in the `daemon` pane of the `runs` tab;
/// a workspace made before has it in a pane labelled `b42d`, bottom right of the board tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Migration {
    /// No such pane: nothing to move.
    None,
    /// The board has its panes. Close the old pane (which stops the daemon in it; `up` starts
    /// it again on the `runs` tab), then split `below` down into the `prs` pane, where the old
    /// pane was. With no pane to split, the old pane is only closed: a pane that is gone
    /// stays gone.
    Replace {
        legacy: String,
        below: Option<String>,
    },
    /// The `prs` pane exists already (an earlier `up` was cut short): only close the old pane.
    Close { legacy: String },
    /// The workspace has no board yet: build it around the old pane, then close that.
    Build { legacy: String },
}

/// The panes that can sit above the PRs pane, in the order the migration tries them.
const ABOVE_PRS: [&str; 3] = [STEPS_LABEL, CHAT_LABEL, BOARD_LABEL];

/// Plan the move of the daemon out of the board tab from `panes`.
pub fn plan_migration(panes: &[Pane]) -> Migration {
    let by = |label: &str| {
        panes
            .iter()
            .find(|p| p.label.as_deref() == Some(label))
            .map(|p| p.id.clone())
    };
    let Some(legacy) = by(LEGACY_DAEMON_LABEL) else {
        return Migration::None;
    };
    if by(BOARD_LABEL).is_none() {
        return Migration::Build { legacy };
    }
    if by(PRS_LABEL).is_some() {
        return Migration::Close { legacy };
    }
    Migration::Replace {
        below: ABOVE_PRS.iter().find_map(|l| by(l)),
        legacy,
    }
}

/// What `b42 up` does for an existing workspace: move a daemon pane out of the board tab
/// ([`plan_migration`]), build the layout when it has no `board` pane, else [`ensure_in`].
/// The daemon itself is started by the caller, in the pane of the `runs` tab.
pub fn up_existing(h: &Herdr, ws: &str, o: &Opts) -> Result<Restarted> {
    let panes = list_panes(h, ws)?;
    let mut done: Restarted = vec![];
    match plan_migration(&panes) {
        Migration::None => {}
        Migration::Close { legacy } => {
            h.run(&["pane", "close", &legacy])?;
        }
        Migration::Replace { legacy, below } => {
            h.run(&["pane", "close", &legacy])?;
            if let Some(below) = below {
                let prs = split(h, &below, "down", KEEP_STEPS_ROW, None)?;
                h.run(&["pane", "rename", &prs, Kind::Prs.label()])?;
                if let Some(cmd) = Kind::Prs.command(o) {
                    h.run(&["pane", "run", &prs, &cmd])?;
                }
                done.push(Kind::Prs.label());
            }
        }
        Migration::Build { legacy } => {
            // The old pane is the seed's neighbour: split it, the new pane is the bureau42
            // panel. Closing the old pane after that gives its room to the board.
            let seed = split(h, &legacy, "right", KEEP_LEFT_COLUMN, None)?;
            build(h, ws, &seed, o)?;
            h.run(&["pane", "close", &legacy])?;
            return Ok(KINDS
                .iter()
                .chain(&PLAN_KINDS)
                .chain(&DATA_KINDS)
                .map(|k| k.label())
                .collect());
        }
    }
    done.extend(ensure_in(h, ws, o)?);
    // After the restarts, so nothing is typed a second time into the new panes.
    done.extend(replace_old_plan_pane(h, ws, o)?);
    Ok(done)
}

/// Replace the pane `plan` of the tab `plan`, with the `plan-chat` beside it, by the panes of
/// [`plan_layout`]. A `plan` pane elsewhere is left.
fn replace_old_plan_pane(h: &Herdr, ws: &str, o: &Opts) -> Result<Restarted> {
    let panes = list_panes(h, ws)?;
    let old: Vec<&Pane> = panes
        .iter()
        .filter(|p| p.label.as_deref() == Some(OLD_PLAN_LABEL))
        .collect();
    if old.is_empty() {
        return Ok(vec![]);
    }
    let tabs = list_tabs(h)?;
    let Some((old, tab)) = old.iter().find_map(|p| {
        let tab = tabs.iter().find(|t| {
            p.tab_id.as_deref() == Some(t.id.as_str())
                && t.workspace_id.as_deref() == Some(ws)
                && t.label.as_deref() == Some(PLAN_TAB)
        })?;
        Some((*p, tab))
    }) else {
        return Ok(vec![]);
    };
    // The new first pane is split off before the old ones close, so the tab stays.
    let seed = split(h, &old.id, "right", 0.5, None)?;
    for chat in panes.iter().filter(|p| {
        p.label.as_deref() == Some(PLAN_CHAT_LABEL) && p.tab_id.as_deref() == Some(tab.id.as_str())
    }) {
        h.run(&["pane", "close", &chat.id])?;
    }
    h.run(&["pane", "close", &old.id])?;
    start_leaves(h, &plan_layout().root, &seed, o)?;
    Ok(PLAN_KINDS.iter().map(|k| k.label()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(l: &TabLayout) -> Vec<Kind> {
        l.root
            .leaves()
            .into_iter()
            .filter_map(|l| match l {
                Leaf::Kind(k) => Some(k),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_tree_holds_the_panes_of_kinds() {
        let mut got = kinds(&board_layout());
        got.sort_by_key(|k| k.label());
        let mut want = KINDS.to_vec();
        want.sort_by_key(|k| k.label());
        assert_eq!(got, want);
        assert_eq!(kinds(&plan_layout()), PLAN_KINDS);
    }

    #[test]
    fn place_splits_by_the_kept_share() {
        let area = Area {
            x: 6,
            y: 2,
            w: 176,
            h: 49,
        };
        let got = place(&board_layout().root, area);
        let rect = |k: Kind| got.iter().find(|(l, _)| *l == Leaf::Kind(k)).unwrap().1;
        assert_eq!(rect(Kind::Board).w, 56);
        assert_eq!(rect(Kind::Chat).w, 85);
        assert_eq!(rect(Kind::Steps).w, 35);
        let total: u32 = got
            .iter()
            .map(|(_, a)| u32::from(a.w) * u32::from(a.h))
            .sum();
        assert_eq!(total, 176 * 49);
    }

    #[test]
    fn the_runs_tab_has_the_runs_pane_and_run_area_above_the_strip_of_columns() {
        let l = runs_layout();
        assert_eq!(
            l.root.leaves(),
            [
                Leaf::Hint,
                Leaf::Runs,
                Leaf::Strip("daemon"),
                Leaf::Strip("cli")
            ]
        );
        let area = Area {
            x: 6,
            y: 4,
            w: 176,
            h: 47,
        };
        let got = place(&l.root, area);
        let rect = |leaf: Leaf| got.iter().find(|(l, _)| *l == leaf).unwrap().1;
        // The strip is 20 % along the bottom (47 rows: 38 above, 9 below), full width.
        let (daemon, cli) = (rect(Leaf::Strip("daemon")), rect(Leaf::Strip("cli")));
        assert_eq!((daemon.y, daemon.h, cli.y, cli.h), (42, 9, 42, 9));
        // daemon 50 %, cli 50 %, side by side.
        assert_eq!((daemon.x, daemon.w), (6, 88));
        assert_eq!((cli.x, cli.w), (94, 88));
        // Above it the `runs` pane keeps 10 % and the run panes take the rest.
        let (hint, runs) = (rect(Leaf::Hint), rect(Leaf::Runs));
        assert_eq!((hint.y, hint.h, runs.y, runs.h), (4, 4, 8, 34));
        assert_eq!((hint.w, runs.w), (176, 176));
        let total: u32 = got
            .iter()
            .map(|(_, a)| u32::from(a.w) * u32::from(a.h))
            .sum();
        assert_eq!(total, 176 * 47);
    }

    #[test]
    fn a_third_column_is_one_more_entry_in_the_list() {
        let col = |label, share| Column {
            label,
            share,
            start: crate::panes::Start::Caller,
        };
        let cols = [col("a", 50), col("b", 30), col("c", 20)];
        let node = strip_node(&cols);
        assert_eq!(
            node.leaves(),
            [Leaf::Strip("a"), Leaf::Strip("b"), Leaf::Strip("c")]
        );
        let got = place(
            &node,
            Area {
                x: 0,
                y: 0,
                w: 100,
                h: 10,
            },
        );
        assert_eq!(
            got.iter().map(|(_, a)| a.w).collect::<Vec<_>>(),
            [50, 30, 20]
        );
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::tab_moves;

    fn tabs(l: &[&str]) -> Vec<(String, String)> {
        l.iter()
            .map(|s| (format!("t-{s}"), (*s).to_owned()))
            .collect()
    }

    #[test]
    fn runs_made_after_plan_moves_up_to_second_place() {
        let m = tab_moves(&tabs(&["board", "plan", "runs", "data"]));
        assert_eq!(m, vec![("t-runs".to_owned(), 1)]);
    }

    #[test]
    fn the_spec_order_needs_no_move_and_owner_tabs_stay_behind() {
        assert!(tab_moves(&tabs(&["board", "runs", "plan", "data", "mine"])).is_empty());
        let m = tab_moves(&tabs(&["mine", "data", "plan", "runs", "board"]));
        assert_eq!(m.len(), 4);
    }
}
