//! SYS-42 (G3 B4): the workspace of a building feature. No real herdr: a fake script answers and
//! logs; the store is a private schema (see `common`).

mod common;

use b42_herdr::feature_ws::{self, Want};
use b42_herdr::{Herdr, feature_ws::reconcile};
use common::*;
use std::path::{Path, PathBuf};

/// A fake herdr that keeps `ws.json` and `panes.json` as the test sets them, and answers
/// `workspace create` and `pane split` with new ids.
fn fake_ws(root: &Path, workspaces: &str, panes: &str) -> Fake {
    let f = fake(root, workspaces, panes, true);
    let bin = root.join("herdr");
    let log = root.join("calls.log");
    let script = format!(
        r#"#!/bin/sh
echo "XDG=$XDG_CONFIG_HOME :: $*" >> "{log}"
case "$1 $2" in
  "workspace list") cat "{root}/ws.json" ;;
  "workspace create") echo '{{"result":{{"workspace":{{"workspace_id":"w9"}},"root_pane":{{"pane_id":"w9:p1"}}}}}}' ;;
  "pane list") cat "{root}/panes.json" ;;
  "pane split") n=$(cat "{root}/n" 2>/dev/null || echo 2); echo $((n+1)) > "{root}/n"; echo "{{\"result\":{{\"pane\":{{\"pane_id\":\"w9:p$n\"}}}}}}" ;;
  "pane layout") cat "{root}/layout.json" 2>/dev/null || echo '{{"result":{{}}}}' ;;
  "pane process-info") cat "{root}/proc-$4.json" 2>/dev/null || echo '{{"result":{{}}}}' ;;
  *) echo '{{"result":{{}}}}' ;;
esac
"#,
        log = log.display(),
        root = root.display(),
    );
    std::fs::write(&bin, script).unwrap();
    f
}

fn tails(f: &Fake) -> Vec<String> {
    f.calls()
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap().to_owned())
        .collect()
}

fn want(building: bool, running: &[i64], recent: &[i64]) -> Want {
    Want {
        feature_id: 1,
        reference: "demo F4".into(),
        issue: 4,
        repo: "o/demo".into(),
        building,
        running: running.to_vec(),
        recent: recent.to_vec(),
        interactive: vec![],
    }
}

const NO_WS: &str = r#"{"result":{"workspaces":[{"label":"bureau","workspace_id":"w2"}]}}"#;
const WS: &str = r#"{"result":{"workspaces":[{"label":"bureau","workspace_id":"w2"},{"label":"feature demo F4","workspace_id":"w9"}]}}"#;

fn b42() -> PathBuf {
    PathBuf::from("/bin/b42")
}

#[test]
fn sys42_a_building_feature_gets_a_workspace_with_rail_runs_and_spec() {
    let root = tmp("ws-open");
    let f = fake_ws(&root, NO_WS, r#"{"result":{"panes":[]}}"#);
    let rep = reconcile(&f.herdr, &[want(true, &[], &[])], &b42()).unwrap();
    assert_eq!(rep.opened, vec!["feature demo F4"]);
    let t = tails(&f);
    assert!(
        t.contains(&"workspace create --label feature demo F4 --no-focus".to_owned()),
        "{t:?}"
    );
    // 30 % rail | 40 % runs | 30 % spec
    assert!(t.contains(&"pane split w9:p1 --direction right --ratio 0.3 --no-focus".to_owned()));
    assert!(t.contains(&"pane split w9:p2 --direction right --ratio 0.57 --no-focus".to_owned()));
    assert!(t.contains(&"pane rename w9:p1 rail".to_owned()));
    assert!(t.contains(&"pane rename w9:p2 runs".to_owned()));
    assert!(t.contains(&"pane rename w9:p3 spec".to_owned()));
    assert!(t.contains(&"pane run w9:p1 '/bin/b42' feature 4 --repo 'o/demo'".to_owned()));
    assert!(t.contains(&"pane run w9:p3 '/bin/b42' feature 4 --repo 'o/demo' --spec".to_owned()));
    // The owner's own herdr is never reached.
    let xdg = f.herdr.dir().display().to_string();
    assert!(
        f.calls()
            .iter()
            .all(|c| c.starts_with(&format!("XDG={xdg} ")))
    );
}

#[test]
fn sys42_the_first_run_goes_into_the_workspace_under_the_runs_pane_and_the_next_stands_beside_it() {
    let root = tmp("ws-runs");
    let panes = r#"{"result":{"panes":[{"pane_id":"w9:p1","label":"rail"},{"pane_id":"w9:p3","label":"runs"},{"pane_id":"w9:p4","label":"spec"}]}}"#;
    let f = fake_ws(&root, WS, panes);
    let rep = reconcile(&f.herdr, &[want(true, &[11], &[])], &b42()).unwrap();
    assert!(rep.opened.is_empty(), "the workspace exists");
    assert_eq!(rep.run_panes, vec![11]);
    let t = tails(&f);
    assert!(t.contains(&"pane split w9:p3 --direction down --ratio 0.1 --no-focus".to_owned()));
    assert!(t.contains(&"pane rename w9:p2 run-11".to_owned()));
    assert!(t.contains(&"pane run w9:p2 '/bin/b42' step follow 11".to_owned()));
    assert!(!t.iter().any(|c| c.starts_with("workspace create")));

    // A second run splits the first run pane to the right, never the rail or the spec.
    let panes2 = r#"{"result":{"panes":[{"pane_id":"w9:p1","label":"rail"},{"pane_id":"w9:p2","label":"run-11"},{"pane_id":"w9:p3","label":"runs"},{"pane_id":"w9:p4","label":"spec"}]}}"#;
    let root2 = tmp("ws-runs2");
    let f2 = fake_ws(&root2, WS, panes2);
    std::fs::write(
        root2.join("proc-w9:p2.json"),
        r#"{"result":{"process_info":{"foreground_processes":[{"argv":["/bin/b42","step","follow","11"]}]}}}"#,
    )
    .unwrap();
    reconcile(&f2.herdr, &[want(true, &[11, 12], &[])], &b42()).unwrap();
    let t2 = tails(&f2);
    assert!(t2.contains(&"pane split w9:p2 --direction right --ratio 0.67 --no-focus".to_owned()));
}

#[test]
fn sys42_a_run_pane_closes_10_minutes_after_the_run_ended_and_not_before() {
    let root = tmp("ws-expire");
    let panes = r#"{"result":{"panes":[{"pane_id":"w9:p1","label":"rail"},{"pane_id":"w9:p2","label":"run-5"},{"pane_id":"w9:p5","label":"run-6"},{"pane_id":"w9:p6","label":"run-7"}]}}"#;
    let f = fake_ws(&root, WS, panes);
    // 5 is over for good, 6 ended 9 minutes ago, 7 runs.
    reconcile(&f.herdr, &[want(true, &[7], &[6])], &b42()).unwrap();
    let closed: Vec<String> = tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane close"))
        .collect();
    assert_eq!(closed, vec!["pane close w9:p2"]);
}

#[test]
fn sys42_a_built_workspace_is_kept_then_closed_and_others_are_left_alone() {
    let root = tmp("ws-close");
    let both = r#"{"result":{"workspaces":[{"label":"bureau","workspace_id":"w2"},{"label":"feature demo F4","workspace_id":"w9"},{"label":"feature demo F5","workspace_id":"w8"}]}}"#;
    let f = fake_ws(&root, both, r#"{"result":{"panes":[]}}"#);
    // demo F4 built 3 minutes ago (wanted, not building); demo F5 is no longer wanted.
    let rep = reconcile(&f.herdr, &[want(false, &[], &[])], &b42()).unwrap();
    assert_eq!(rep.closed, vec!["feature demo F5"]);
    let t = tails(&f);
    assert!(t.contains(&"workspace close w8".to_owned()));
    assert!(!t.contains(&"workspace close w9".to_owned()));
    assert!(
        !t.contains(&"workspace close w2".to_owned()),
        "bureau stays"
    );
    // A built feature without a workspace gets none.
    let root2 = tmp("ws-nonew");
    let f2 = fake_ws(&root2, NO_WS, r#"{"result":{"panes":[]}}"#);
    let rep2 = reconcile(&f2.herdr, &[want(false, &[], &[])], &b42()).unwrap();
    assert!(rep2.opened.is_empty());
    assert!(!tails(&f2).iter().any(|c| c.starts_with("workspace create")));
}

#[test]
fn sys42_a_restarted_herdr_gets_its_rail_and_spec_panes_started_again() {
    let root = tmp("ws-restart");
    let panes = r#"{"result":{"panes":[{"pane_id":"w9:p1","label":"rail"},{"pane_id":"w9:p3","label":"runs"},{"pane_id":"w9:p4","label":"spec"}]}}"#;
    let f = fake_ws(&root, WS, panes);
    std::fs::write(
        root.join("proc-w9:p1.json"),
        r#"{"result":{"process_info":{"foreground_processes":[{"argv":["/bin/sh"]}]}}}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("proc-w9:p4.json"),
        r#"{"result":{"process_info":{"foreground_processes":[{"argv":["/bin/b42","feature","4","--repo","o/demo","--spec"]}]}}}"#,
    )
    .unwrap();
    reconcile(&f.herdr, &[want(true, &[], &[])], &b42()).unwrap();
    let runs: Vec<String> = tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane run"))
        .collect();
    assert_eq!(
        runs,
        vec!["pane run w9:p1 '/bin/b42' feature 4 --repo 'o/demo'"]
    );
}

#[test]
fn without_a_running_herdr_the_workspaces_are_skipped_silently() {
    let root = tmp("ws-down");
    let f = fake(&root, NO_WS, "{}", false);
    let rep = reconcile(&f.herdr, &[want(true, &[1], &[])], &b42()).unwrap();
    assert_eq!(rep, feature_ws::Report::default());
    assert!(f.calls().is_empty());
}

#[tokio::test]
async fn sys42_the_store_decides_who_is_wanted_building_or_built_within_10_minutes_also_accepted() {
    let db = test_db().await;
    let repo: i64 = sqlx::query_scalar("select id from repos where name = 'demo'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let mut ids = vec![];
    // (issue, state, minutes since the last change, minutes since `built`)
    for (issue, state, ago, built) in [
        (4, "building", 60, None),
        (5, "built", 3, Some(3)),
        (6, "built", 30, Some(30)),
        (7, "planned", 0, None),
        // Accept moved it on 2 minutes after `built`: it stays.
        (8, "accepted", 1, Some(3)),
        // Built 11 minutes ago: closes, however recent the last change.
        (9, "accepted", 0, Some(11)),
        (10, "built", 0, Some(11)),
        (11, "dropped", 0, Some(2)),
    ] {
        let id: i64 = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state, updated_at, built_at) \
             values ($1, $2, 't', $3, now() - make_interval(mins => $4), \
                     now() - make_interval(mins => $5)) returning id",
        )
        .bind(repo)
        .bind(issue)
        .bind(state)
        .bind(ago)
        .bind(built)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        ids.push(id);
    }
    // Story runs of feature 4: running (interactive), ended 2 min ago, ended 40 min ago, and a
    // feature run (no story) that is not this module's.
    for (story, status, session, ago) in [
        (Some("a"), "running", Some("s"), None),
        (Some("a"), "succeeded", None, Some(2)),
        (Some("b"), "succeeded", None, Some(40)),
        (None, "running", None, None),
    ] {
        sqlx::query(
            "insert into step_runs (feature_id, story_id, step, input_hash, status, model, \
                                    session_id, ended_at) \
             values ($1, $2, 'test', gen_random_uuid()::text, $3, 'm', $4, \
                     now() - make_interval(mins => $5))",
        )
        .bind(ids[0])
        .bind(story)
        .bind(status)
        .bind(session)
        .bind(ago)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let wants = feature_ws::load_wanted(&db.pool).await.unwrap();
    let names: Vec<(&str, bool)> = wants
        .iter()
        .map(|w| (w.reference.as_str(), w.building))
        .collect();
    assert_eq!(
        names,
        vec![("demo F4", true), ("demo F5", false), ("demo F8", false)]
    );
    assert_eq!(wants[0].running.len(), 1);
    assert_eq!(wants[0].interactive, wants[0].running);
    assert_eq!(
        wants[0].recent.len(),
        1,
        "only the run that ended 2 minutes ago"
    );
    assert_eq!(wants[0].repo, "o/demo");
    // The runs tab no longer shows the story runs.
    assert!(
        b42_herdr::panes::running_runs(&db.pool)
            .await
            .unwrap()
            .len()
            <= 1
    );
    let _ = Herdr::at;
}
