//! F179 story `decide-run`: herdr and a deciding run, which has no bug and no feature.

mod common;

use b42_herdr::{panes, tokens};
use common::*;
use std::path::Path;
use std::time::Duration;

#[tokio::test]
async fn a_running_decide_run_is_a_running_not_an_interactive_run_with_a_named_token() {
    let db = test_db().await;
    let id: i64 = sqlx::query_scalar(
        "insert into step_runs (step, input_hash, status, model) \
         values ('decide', 'h', 'running', 'm') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();

    assert_eq!(panes::running_runs(&db.pool).await.unwrap(), [id]);
    assert!(panes::interactive_runs(&db.pool).await.unwrap().is_empty());

    // The run has its follow pane on the Runs tab.
    let root = tmp("decide");
    let none_yet = r#"{"result":{"panes":[{"pane_id":"w2:p20","tab_id":"w2:t2"}]}}"#;
    let f = fake(&root, WORKSPACES, none_yet, true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    panes::sync(&f.herdr, &db.pool, Path::new("/opt/b42"))
        .await
        .unwrap();
    let follow = format!("step follow {id}");
    assert!(
        f.calls().iter().any(|c| c.contains(&follow)),
        "{:?}",
        f.calls()
    );

    // The same pane, as herdr lists it from now on.
    let listed = format!(
        r#"{{"result":{{"panes":[{{"pane_id":"w2:p2","label":"run-{id}","tab_id":"w2:t2"}}]}}}}"#
    );
    std::fs::write(root.join("panes.json"), listed).unwrap();

    let snap = tokens::load(&db.pool, "22:31").await.unwrap();
    assert_eq!(snap.runs.len(), 1);
    assert_eq!(
        (snap.runs[0].run_id, snap.runs[0].step.as_str()),
        (id, "decide")
    );
    let failures = tokens::report_budgeted(
        &f.herdr,
        &snap,
        Duration::from_secs(300),
        Duration::from_secs(120),
    );
    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        f.calls().iter().any(|c| c.contains("b42_run=decide")),
        "{:?}",
        f.calls()
    );
    assert!(
        !snap.runs[0].reference.trim().is_empty(),
        "the token names no work for the run: {:?}",
        snap.runs[0]
    );
}
