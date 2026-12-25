mod common;

use b42_herdr::tokens::{self, Failure, FailureLog, RunRow, Snapshot};
use common::*;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

fn snap(needs: i64, runs: &[(i64, &str, &str)]) -> Snapshot {
    Snapshot {
        needs,
        at: "22:31".into(),
        runs: runs
            .iter()
            .map(|(id, step, reference)| RunRow {
                run_id: *id,
                step: (*step).into(),
                reference: (*reference).into(),
            })
            .collect(),
    }
}

/// `tokens::report` with budgets so large that a loaded machine cannot spend
/// them: these tests check what is reported, not how fast herdr answers (the
/// budget itself is tested by the hanging-call test).
fn report(h: &b42_herdr::Herdr, snap: &Snapshot) -> Vec<Failure> {
    tokens::report_budgeted(h, snap, Duration::from_secs(300), Duration::from_secs(120))
}

fn tails(f: &Fake) -> Vec<String> {
    f.calls()
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap().to_owned())
        .collect()
}

/// Replace the fake herdr by a script of `body` (it sees `$1 $2` as usual).
fn script(f: &Fake, root: &std::path::Path, body: &str) {
    let log = f.log.display();
    let text = format!("#!/bin/sh\necho \"x :: $*\" >> \"{log}\"\n{body}\n");
    let bin = root.join("herdr");
    std::fs::write(&bin, text).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn u3_token_texts() {
    assert_eq!(tokens::needs_text(0), "");
    assert_eq!(tokens::needs_text(2), "2 need you");
    assert_eq!(tokens::state_text("22:31"), "daemon ● 22:31");
    assert_eq!(tokens::run_text("shape", "demo F23"), "shape demo F23");
}

#[test]
fn u3_a_pass_reports_workspace_tokens_and_the_token_of_each_run_pane() {
    let root = tmp("tok-pass");
    let f = fake(&root, WORKSPACES, PANES, true);
    let failures = report(
        &f.herdr,
        &snap(2, &[(7, "shape", "demo F23"), (8, "fix", "x#1")]),
    );
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(
        tails(&f),
        vec![
            "workspace list",
            "workspace report-metadata w2 --source b42 --token b42_needs=2 need you",
            "workspace report-metadata w2 --source b42 --token b42_state=daemon ● 22:31",
            "pane list --workspace w2",
            // run-8 has no pane (the pane loop opens it): nothing to report.
            "pane report-metadata w2:p2 --source b42 --token b42_run=shape demo F23",
        ]
    );
}

#[test]
fn u3_no_open_inbox_item_clears_the_needs_token() {
    let root = tmp("tok-clear");
    let f = fake(&root, WORKSPACES, PANES, true);
    report(&f.herdr, &snap(0, &[]));
    assert!(tails(&f).contains(
        &"workspace report-metadata w2 --source b42 --clear-token b42_needs".to_string()
    ));
    assert!(!tails(&f).iter().any(|c| c.starts_with("pane ")));
}

#[test]
fn u3_without_herdr_or_workspace_nothing_is_reported_and_nothing_fails() {
    let root = tmp("tok-down");
    let f = fake(&root, WORKSPACES, PANES, false);
    assert!(report(&f.herdr, &snap(1, &[(7, "fix", "x#1")])).is_empty());
    assert!(f.calls().is_empty());
    let root = tmp("tok-nows");
    let ws = r#"{"result":{"workspaces":[{"label":"other","workspace_id":"w1"}]}}"#;
    let f = fake(&root, ws, PANES, true);
    assert!(report(&f.herdr, &snap(1, &[(7, "fix", "x#1")])).is_empty());
    assert_eq!(tails(&f), vec!["workspace list"]);
}

#[test]
fn u3_a_failing_herdr_call_does_not_stop_the_pass() {
    let root = tmp("tok-fail");
    let f = fake(&root, WORKSPACES, PANES, true);
    script(
        &f,
        &root,
        &format!(
            r#"case "$1 $2" in
  "workspace list") cat "{ws}" ;;
  "pane list") cat "{panes}" ;;
  *) echo "boom" >&2; exit 1 ;;
esac"#,
            ws = root.join("ws.json").display(),
            panes = root.join("panes.json").display()
        ),
    );
    let failures = report(&f.herdr, &snap(1, &[(7, "fix", "x#1")]));
    let kinds: Vec<_> = failures.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        ["workspace tokens", "workspace tokens", "pane tokens"]
    );
    // Every call was still made after the first failure.
    assert_eq!(tails(&f).len(), 5);
    assert!(format!("{:#}", failures[0].error).contains("boom"));
}

#[test]
fn u3_a_herdr_that_does_not_start_is_one_failure_and_not_a_panic() {
    let root = tmp("tok-nobin");
    let mut f = fake(&root, WORKSPACES, PANES, true);
    f.herdr = f.herdr.clone().with_bin(root.join("no-such-herdr"));
    let failures = report(&f.herdr, &snap(1, &[(7, "fix", "x#1")]));
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].kind, "herdr");
}

#[test]
fn u3_a_hanging_herdr_call_is_cut_off_by_the_budget() {
    let root = tmp("tok-hang");
    let f = fake(&root, WORKSPACES, PANES, true);
    script(&f, &root, "exec sleep 30");
    let start = Instant::now();
    let failures = tokens::report_within(&f.herdr, &snap(1, &[]), Duration::from_millis(300));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(failures.len(), 1);
    assert!(format!("{:#}", failures[0].error).contains("no answer"));
}

#[test]
fn u3_a_failure_is_logged_once_per_kind_until_it_goes_away() {
    let fail = |kind, msg: &str| Failure {
        kind,
        error: anyhow::anyhow!("{msg}"),
    };
    let mut log = FailureLog::default();
    assert_eq!(log.update(&[fail("herdr", "down")]).len(), 1);
    assert!(log.update(&[fail("herdr", "down")]).is_empty());
    // Another kind is logged on its own; two failures of one kind, once.
    let lines = log.update(&[
        fail("herdr", "down"),
        fail("pane tokens", "x"),
        fail("pane tokens", "x"),
    ]);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("pane tokens"));
    // Healthy pass, then the same failure again: logged again.
    assert!(log.update(&[]).is_empty());
    assert_eq!(log.update(&[fail("herdr", "down")]).len(), 1);
}
