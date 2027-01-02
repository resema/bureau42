//! Bug #468: a lost run blocks its own rerun with "already has the same input".
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::lost::mark_lost_runs;
use b42_runner::{RunRequest, Step, StepOutcome, StepSpec, run_step};
use common::{TestDb, fixture_lines, remote, test_db};
use std::path::Path;

async fn feature(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         select repo_id, 1, 't', 'b', 'cut-ok' from bugs where id = $1 returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// The lane asks for the same step with the same input each time.
async fn build(
    db: &TestDb,
    rt: &FakeRuntime,
    url: &str,
    runs: &Path,
    feature_id: i64,
) -> anyhow::Result<StepOutcome> {
    let mut spec = StepSpec::for_feature(Step::Build, feature_id, "build it");
    spec.pack
        .insert("feature.md".into(), "# the feature".into());
    let req = RunRequest {
        spec,
        repo_url: url.into(),
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.into(),
    };
    run_step(&db.pool, rt, &FakeToken("t".into()), &ClaudeAgent, &req).await
}

#[tokio::test]
async fn a_lost_run_does_not_block_its_rerun() {
    let db = test_db().await;
    let feature_id = feature(&db).await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let first = build(&db, &rt, &url, runs.path(), feature_id)
        .await
        .unwrap();

    // The daemon stops while the run is in flight; the next start marks it lost.
    sqlx::query(
        "update step_runs set status = 'running', exit_reason = null, ended_at = null \
         where id = $1",
    )
    .bind(first.run_id)
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        mark_lost_runs(&db.pool, &rt).await.unwrap(),
        vec![first.run_id]
    );

    let again = build(&db, &rt, &url, runs.path(), feature_id)
        .await
        .expect("the rerun of a lost run is not refused");
    assert_eq!(again.status, "succeeded");
    assert_ne!(again.run_id, first.run_id);
    assert_eq!(rt.starts(), 2);
}

#[tokio::test]
async fn the_same_input_refusal_of_a_feature_names_a_feature() {
    let db = test_db().await;
    let feature_id = feature(&db).await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    build(&db, &rt, &url, runs.path(), feature_id)
        .await
        .unwrap();

    let text = build(&db, &rt, &url, runs.path(), feature_id)
        .await
        .expect_err("same input is refused")
        .to_string();
    assert!(text.contains("same input"), "{text}");
    assert!(text.contains("feature"), "{text}");
    assert!(!text.contains("bug"), "{text}");
}
