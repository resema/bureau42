//! The tokens the daemon reports on every pass (U3), for the sidebar rows of
//! bureau42's herdr (`$b42_needs`, `$b42_state`, `$b42_run`, see
//! `instance::UI_BLOCK`). herdr loses tokens on a restart; the next pass
//! brings them back.
//!
//! Reporting is best effort: a failing herdr call is returned as a
//! [`Failure`] and never stops the pass.

use crate::Herdr;
use crate::panes::{self, WORKSPACE, run_label};
use anyhow::{Result, bail};
use sqlx::{PgPool, Row};
use std::time::{Duration, Instant};

/// `--source` of every report: herdr drops our tokens by source.
pub const SOURCE: &str = "b42";
/// Workspace token: open inbox items, empty when none.
pub const NEEDS: &str = "b42_needs";
/// Workspace token: the daemon's state.
pub const STATE: &str = "b42_state";
/// Pane token: what a run is doing.
pub const RUN: &str = "b42_run";

/// How long one herdr call may take.
pub const CALL_BUDGET: Duration = Duration::from_secs(2);
/// How long all calls of one pass may take together; the rest is skipped.
pub const PASS_BUDGET: Duration = Duration::from_secs(4);

/// A running step run, as the run pane shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub run_id: i64,
    pub step: String,
    /// `repo#issue`.
    pub reference: String,
}

/// What one pass reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub needs: i64,
    /// Time of the pass, `HH:MM`.
    pub at: String,
    pub runs: Vec<RunRow>,
}

/// `2 need you`; empty when nothing waits.
pub fn needs_text(open: i64) -> String {
    if open > 0 {
        format!("{open} need you")
    } else {
        String::new()
    }
}

/// `daemon ● 22:31`: the daemon is up, its last pass at `at`.
pub fn state_text(at: &str) -> String {
    format!("daemon ● {at}")
}

/// `shape demo#23`.
pub fn run_text(step: &str, reference: &str) -> String {
    format!("{step} {reference}")
}

/// The arguments of `herdr workspace report-metadata` (herdr 0.9.5 `--help`:
/// the workspace id is positional, `--source` is required). An empty value
/// clears the token with `--clear-token`.
pub fn workspace_args(workspace: &str, name: &str, value: &str) -> Vec<String> {
    metadata_args("workspace", workspace, name, value)
}

/// The arguments of `herdr pane report-metadata`; as [`workspace_args`].
pub fn pane_args(pane: &str, name: &str, value: &str) -> Vec<String> {
    metadata_args("pane", pane, name, value)
}

fn metadata_args(kind: &str, id: &str, name: &str, value: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![
        kind.into(),
        "report-metadata".into(),
        id.into(),
        "--source".into(),
        SOURCE.into(),
    ];
    if value.is_empty() {
        v.extend(["--clear-token".into(), name.into()]);
    } else {
        v.extend(["--token".into(), format!("{name}={value}")]);
    }
    v
}

/// What the database says now; `at` is the time of this pass's heartbeat.
pub async fn load(pool: &PgPool, at: &str) -> Result<Snapshot> {
    let needs: i64 = sqlx::query_scalar("select count(*) from inbox_items where answer is null")
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query(
        "select s.id, s.step, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number) \
                    as reference \
         from step_runs s \
         left join bugs b on b.id = s.bug_id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.id = s.feature_id \
         left join repos rf on rf.id = f.repo_id \
         where s.status = 'running' order by s.id",
    )
    .fetch_all(pool)
    .await?;
    let mut runs = vec![];
    for r in &rows {
        runs.push(RunRow {
            run_id: r.try_get("id")?,
            step: r.try_get("step")?,
            reference: r
                .try_get::<Option<String>, _>("reference")?
                .unwrap_or_default(),
        });
    }
    Ok(Snapshot {
        needs,
        at: at.to_owned(),
        runs,
    })
}

/// A herdr call of a pass that failed. `kind` names what failed, so the
/// daemon can log each kind once.
#[derive(Debug)]
pub struct Failure {
    pub kind: &'static str,
    pub error: anyhow::Error,
}

/// Report `snap` to the instance. Without a socket (herdr not started) there
/// is nothing to do and nothing to complain about. Returns every call that
/// failed; the rest of the pass goes on after a failure.
pub fn report(h: &Herdr, snap: &Snapshot) -> Vec<Failure> {
    report_within(h, snap, PASS_BUDGET)
}

pub fn report_within(h: &Herdr, snap: &Snapshot, pass: Duration) -> Vec<Failure> {
    report_budgeted(h, snap, pass, CALL_BUDGET)
}

/// [`report`] with both budgets given: `pass` for all calls together, `call`
/// for each one.
pub fn report_budgeted(
    h: &Herdr,
    snap: &Snapshot,
    pass: Duration,
    call_budget: Duration,
) -> Vec<Failure> {
    let mut failures = vec![];
    if !h.socket().exists() {
        return failures;
    }
    let start = Instant::now();
    let call = |args: &[String]| -> Result<String> {
        let left = pass.saturating_sub(start.elapsed());
        if left.is_zero() {
            bail!("the budget of the pass is spent");
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        h.run_within(&args, left.min(call_budget))
    };
    let mut fail =
        |kind: &'static str, error: anyhow::Error| failures.push(Failure { kind, error });

    let ws = match call(&["workspace".into(), "list".into()])
        .and_then(|out| panes::parse_workspace_id(&out, WORKSPACE))
    {
        Ok(Some(ws)) => ws,
        Ok(None) => return failures,
        Err(e) => {
            fail("herdr", e);
            return failures;
        }
    };
    for (name, value) in [
        (NEEDS, needs_text(snap.needs)),
        (STATE, state_text(&snap.at)),
    ] {
        if let Err(e) = call(&workspace_args(&ws, name, &value)) {
            fail("workspace tokens", e);
        }
    }
    if snap.runs.is_empty() {
        return failures;
    }
    let found = call(&["pane".into(), "list".into(), "--workspace".into(), ws])
        .and_then(|out| panes::parse_panes(&out));
    let found = match found {
        Ok(p) => p,
        Err(e) => {
            fail("pane list", e);
            return failures;
        }
    };
    for run in &snap.runs {
        let label = run_label(run.run_id);
        let Some(pane) = found.iter().find(|p| p.label.as_deref() == Some(&label)) else {
            continue;
        };
        let text = run_text(&run.step, &run.reference);
        if let Err(e) = call(&pane_args(&pane.id, RUN, &text)) {
            fail("pane tokens", e);
        }
    }
    failures
}

/// Log each kind of failure once: a message is printed when it differs from
/// the last one of its kind, and forgotten when the kind succeeds again.
#[derive(Debug, Default)]
pub struct FailureLog {
    last: Vec<(&'static str, String)>,
}

impl FailureLog {
    /// Lines to print for this pass's failures.
    pub fn update(&mut self, failures: &[Failure]) -> Vec<String> {
        let mut lines = vec![];
        let mut now: Vec<(&'static str, String)> = vec![];
        for f in failures {
            let msg = format!("{:#}", f.error);
            if !now.iter().any(|(k, _)| *k == f.kind) {
                now.push((f.kind, msg.clone()));
                if !self.last.iter().any(|(k, m)| *k == f.kind && *m == msg) {
                    lines.push(format!("b42d: tokens: {}: {msg}", f.kind));
                }
            }
        }
        self.last = now;
        lines
    }
}
