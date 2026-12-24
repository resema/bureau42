//! Runs a restarted daemon lost (ADR-0010 item 4).
mod common;
use b42_runner::fake::FakeRuntime;
use b42_runner::lost::mark_lost_runs;
use common::test_db;

async fn run(db: &common::TestDb, hash: &str, status: &str) -> i64 {
    sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status, model) \
         values ($1, 'fix', $2, $3, 'm') returning id",
    )
    .bind(db.bug_id)
    .bind(hash)
    .bind(status)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn lost_running_runs_are_marked_failed_and_their_containers_removed() {
    let db = test_db().await;
    let a = run(&db, "h1", "running").await;
    let b = run(&db, "h2", "running").await;
    let done = run(&db, "h3", "succeeded").await;
    let rt = FakeRuntime::default();
    let ids = mark_lost_runs(&db.pool, &rt).await.unwrap();
    assert_eq!(ids, vec![a, b]);
    let rows: Vec<(i64, String, Option<String>, bool)> = sqlx::query_as(
        "select id, status, exit_reason, ended_at is not null from step_runs order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            (a, "failed".into(), Some("lost".into()), true),
            (b, "failed".into(), Some("lost".into()), true),
            (done, "succeeded".into(), None, false),
        ]
    );
    let mut names = rt.removed_names.lock().unwrap().clone();
    names.sort();
    assert_eq!(names, vec![format!("b42-run-{a}"), format!("b42-run-{b}")]);
}

#[tokio::test]
async fn lost_nothing_running_changes_nothing() {
    let db = test_db().await;
    run(&db, "h1", "failed").await;
    let rt = FakeRuntime::default();
    assert!(mark_lost_runs(&db.pool, &rt).await.unwrap().is_empty());
    assert!(rt.removed_names.lock().unwrap().is_empty());
}
