//! The feature workspace (G3 B4, SYS-42, design Q6 option A): a herdr workspace for each feature
//! that is `building`. Left, the `rail` pane (`b42 feature <n>`: steps, stories with state, DAG);
//! in the centre the run panes of the feature's stories (closed 10 minutes after each run ends,
//! as on the `runs` tab, SYS-29); right, the `spec` pane (`b42 feature <n> --spec`). The
//! workspace opens when the feature turns `building` and closes 10 minutes after it turned
//! `built`, also when Accept makes it `accepted` sooner (`features.built_at`). The run
//! panes of story runs open here and not on the `runs` tab, which keeps the bug runs (see
//! `panes::running_runs`).
//!
//! The run helpers (labels, expiry, commands) are `panes`'s; only the layout is new.
//!
//! `ASSUMPTION` (Q6 fixes the three parts, not these): the workspace label is `feature
//! <repo> F<issue>`; the widths are 30 % rail, 40 % runs, 30 % spec; the `runs` pane keeps 10 %
//! of the centre until the first run (as on the `runs` tab); a new run splits the largest run
//! pane downwards, so the runs stack in the centre column; a feature in `exception` is not kept
//! after `built` (`built` goes only to `accepted` or `dropped`, so the case does not arise). A
//! pane the owner closed stays closed.

use crate::Herdr;
use crate::panes::{
    self, Pane, expired_run_panes, hint_command, is_attach, is_follow, list_panes, missing_runs,
    needs_start, pane_command, parse_pane_sizes, run_label, run_of_label, shell_quote,
};
use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::path::Path;

/// Every feature workspace's label starts with this.
pub const LABEL_PREFIX: &str = "feature ";
pub const RAIL_LABEL: &str = "rail";
pub const SPEC_LABEL: &str = "spec";
/// The centre pane before the first run: it prints one line and waits.
pub const RUNS_LABEL: &str = "runs";
/// The rail keeps this share of the width.
pub const KEEP_RAIL: f32 = 0.3;
/// Of the width right of the rail, the runs keep this share (40 % of the whole).
pub const KEEP_RUNS: f32 = 0.57;
/// The `runs` pane keeps this share of the centre until the first run.
pub const KEEP_HINT: f32 = 0.1;
/// A workspace stays this many minutes after `built`.
pub const KEEP_BUILT_MIN: i64 = panes::RUN_PANE_KEEP_MIN;

/// The label of the workspace of `reference` (`demo F4`).
pub fn workspace_label(reference: &str) -> String {
    format!("{LABEL_PREFIX}{reference}")
}

/// `b42 feature <n> --repo <repo>`, with `--spec` for the spec pane.
pub fn rail_command(b42: &Path, issue: i32, repo: &str, spec: bool) -> String {
    format!(
        "{} feature {issue} --repo {}{}",
        shell_quote(&b42.display().to_string()),
        shell_quote(repo),
        if spec { " --spec" } else { "" }
    )
}

/// One workspace the daemon wants open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Want {
    pub feature_id: i64,
    /// `demo F4`.
    pub reference: String,
    pub issue: i32,
    /// `owner/name`.
    pub repo: String,
    /// `building`: the workspace is opened if missing. A `built` or `accepted` one is only kept.
    pub building: bool,
    /// The feature's story runs that run now, ended less than 10 minutes ago, and are
    /// interactive.
    pub running: Vec<i64>,
    pub recent: Vec<i64>,
    pub interactive: Vec<i64>,
}

impl Want {
    pub fn label(&self) -> String {
        workspace_label(&self.reference)
    }
}

/// Features that are `building`, or turned `built` less than 10 minutes ago and are still
/// `built` or `accepted`, with their story runs.
pub async fn load_wanted(pool: &PgPool) -> Result<Vec<Want>> {
    let features = sqlx::query(
        "select f.id, f.issue_number, f.state, r.name || ' F' || f.issue_number as reference, \
                r.github \
         from features f join repos r on r.id = f.repo_id \
         where f.state = 'building' \
            or (f.state in ('built', 'accepted') \
                and f.built_at > now() - make_interval(mins => $1)) \
         order by f.id",
    )
    .bind(KEEP_BUILT_MIN as i32)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::new();
    for f in &features {
        let id: i64 = f.try_get("id")?;
        let runs = sqlx::query(
            "select id, status, session_id is not null as interactive, \
                    ended_at is not null and ended_at > now() - make_interval(mins => $2) \
                        as recent \
             from step_runs where feature_id = $1 and story_id is not null order by id",
        )
        .bind(id)
        .bind(KEEP_BUILT_MIN as i32)
        .fetch_all(pool)
        .await?;
        let mut w = Want {
            feature_id: id,
            reference: f.try_get("reference")?,
            issue: f.try_get("issue_number")?,
            repo: f.try_get("github")?,
            building: f.try_get::<String, _>("state")? == "building",
            ..Default::default()
        };
        for r in &runs {
            let run: i64 = r.try_get("id")?;
            if r.try_get::<String, _>("status")? == "running" {
                w.running.push(run);
                if r.try_get::<bool, _>("interactive")? {
                    w.interactive.push(run);
                }
            } else if r.try_get::<bool, _>("recent")? {
                w.recent.push(run);
            }
        }
        out.push(w);
    }
    Ok(out)
}

/// `(workspace_id, label)` of `workspace list` output.
pub fn parse_workspaces(json: &str) -> Result<Vec<(String, String)>> {
    let v: Value = serde_json::from_str(json).context("herdr workspace list is not JSON")?;
    Ok(v["result"]["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            Some((
                w["workspace_id"].as_str()?.to_owned(),
                w["label"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

/// What one pass did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub opened: Vec<String>,
    pub closed: Vec<String>,
    /// Runs that got a pane.
    pub run_panes: Vec<i64>,
}

fn split(h: &Herdr, pane: &str, dir: &str, keep: f32) -> Result<String> {
    let keep = keep.to_string();
    let out = h.run(&[
        "pane",
        "split",
        pane,
        "--direction",
        dir,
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

fn is_b42_feature(argv: &[String], spec: bool) -> bool {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|f| f == "b42")
        && argv.get(1).map(String::as_str) == Some("feature")
        && argv.iter().any(|a| a == "--spec") == spec
}

/// A new workspace with its three panes; the id of the workspace.
fn open_workspace(h: &Herdr, w: &Want, b42: &Path) -> Result<String> {
    let out = h.run(&["workspace", "create", "--label", &w.label(), "--no-focus"])?;
    let v: Value = serde_json::from_str(&out).context("workspace create is not JSON")?;
    let ws = v["result"]["workspace"]["workspace_id"]
        .as_str()
        .or_else(|| v["result"]["workspace_id"].as_str())
        .context("workspace create returned no workspace id")?
        .to_owned();
    let rail = v["result"]["root_pane"]["pane_id"]
        .as_str()
        .context("workspace create returned no pane")?
        .to_owned();
    let centre = split(h, &rail, "right", KEEP_RAIL)?;
    let spec = split(h, &centre, "right", KEEP_RUNS)?;
    for (pane, label, cmd) in [
        (
            &rail,
            RAIL_LABEL,
            rail_command(b42, w.issue, &w.repo, false),
        ),
        (&centre, RUNS_LABEL, hint_command()),
        (&spec, SPEC_LABEL, rail_command(b42, w.issue, &w.repo, true)),
    ] {
        h.run(&["pane", "rename", pane, label])?;
        h.run(&["pane", "run", pane, &cmd])?;
    }
    Ok(ws)
}

/// The run pane that scores highest by `score(width, height)` (by `pane layout`), else the
/// last one.
fn largest(h: &Herdr, run_panes: &[&Pane], score: fn(u64, u64) -> u64) -> Option<String> {
    let last = run_panes.last()?;
    let sizes = h
        .run(&["pane", "layout", "--pane", &last.id])
        .and_then(|out| parse_pane_sizes(&out))
        .unwrap_or_default();
    run_panes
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
        })
        .map(|(id, _)| id)
        .or_else(|| Some(last.id.clone()))
}

/// Keep the panes of an open workspace in order: close the panes of runs over for 10 minutes,
/// restart the followers and the two `b42 feature` panes a herdr restart left as plain shells,
/// open a pane for every running story run that has none.
fn ensure_panes(h: &Herdr, ws: &str, w: &Want, b42: &Path, rep: &mut Report) -> Result<()> {
    let mut panes = list_panes(h, ws)?;
    let expired: Vec<String> = expired_run_panes(&panes, &w.running, &w.recent)
        .iter()
        .map(|p| p.id.clone())
        .collect();
    for id in &expired {
        h.run(&["pane", "close", id])?;
    }
    panes.retain(|p| !expired.contains(&p.id));
    for (label, spec) in [(RAIL_LABEL, false), (SPEC_LABEL, true)] {
        if let Some(p) = panes.iter().find(|p| p.label.as_deref() == Some(label))
            && needs_start(h, &p.id, |argv| is_b42_feature(argv, spec))
        {
            h.run(&[
                "pane",
                "run",
                &p.id,
                &rail_command(b42, w.issue, &w.repo, spec),
            ])?;
        }
    }
    for run in &w.running {
        let label = run_label(*run);
        let interactive = w.interactive.contains(run);
        if let Some(p) = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(label.as_str()))
            && needs_start(h, &p.id, |argv| {
                if interactive {
                    is_attach(argv, *run)
                } else {
                    is_follow(argv, *run)
                }
            })
        {
            h.run(&["pane", "run", &p.id, &pane_command(b42, *run, interactive)])?;
        }
    }
    for run in missing_runs(&w.running, &panes) {
        let run_panes: Vec<&Pane> = panes
            .iter()
            .filter(|p| p.label.as_deref().and_then(run_of_label).is_some())
            .collect();
        // As on the `runs` tab (SYS-46): side by side. The second run splits the first to the
        // right (the first keeps 67 %), the third the widest to the right (even thirds), from
        // the fourth on the largest splits downwards.
        let target = match run_panes.len() {
            0 => panes
                .iter()
                .find(|p| p.label.as_deref() == Some(RUNS_LABEL))
                .map(|p| (p.id.clone(), "down", KEEP_HINT)),
            1 => Some((
                run_panes[0].id.clone(),
                "right",
                panes::KEEP_FIRST_RUN_COLUMN,
            )),
            2 => largest(h, &run_panes, |w, _| w).map(|p| (p, "right", 0.5)),
            _ => largest(h, &run_panes, |w, h| w * h).map(|p| (p, "down", 0.5)),
        };
        let Some((target, dir, keep)) = target else {
            // The owner closed the centre: no place for a run pane.
            continue;
        };
        let id = split(h, &target, dir, keep)?;
        let label = run_label(run);
        h.run(&["pane", "rename", &id, &label])?;
        h.run(&[
            "pane",
            "run",
            &id,
            &pane_command(b42, run, w.interactive.contains(&run)),
        ])?;
        panes.push(Pane {
            id,
            label: Some(label),
            tab_id: None,
            restore_error: None,
        });
        rep.run_panes.push(run);
    }
    Ok(())
}

/// One pass over `wants`: open the workspace of a building feature that has none, keep the
/// panes of the others, and close every feature workspace that nothing wants (a feature 10
/// minutes past `built`, dropped, or gone). `Ok(empty)` when the instance is not running.
pub fn reconcile(h: &Herdr, wants: &[Want], b42: &Path) -> Result<Report> {
    let mut rep = Report::default();
    if !h.running() {
        return Ok(rep);
    }
    let existing = parse_workspaces(&h.run(&["workspace", "list"])?)?;
    for w in wants {
        let label = w.label();
        let ws = match existing.iter().find(|(_, l)| *l == label) {
            Some((id, _)) => id.clone(),
            None if w.building => {
                rep.opened.push(label);
                open_workspace(h, w, b42)?
            }
            None => continue,
        };
        ensure_panes(h, &ws, w, b42, &mut rep)?;
    }
    for (id, label) in &existing {
        if label.starts_with(LABEL_PREFIX) && !wants.iter().any(|w| w.label() == *label) {
            h.run(&["workspace", "close", id])?;
            rep.closed.push(label.clone());
        }
    }
    Ok(rep)
}

/// One pass of the daemon: read what to show, then reconcile bureau42's herdr.
pub async fn sync(h: &Herdr, pool: &PgPool, b42: &Path) -> Result<Report> {
    let wants = load_wanted(pool).await?;
    let (h, b42) = (h.clone(), b42.to_path_buf());
    tokio::task::spawn_blocking(move || reconcile(&h, &wants, &b42)).await?
}
