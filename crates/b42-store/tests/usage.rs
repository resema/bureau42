mod common;
use common::TestDb;

const REPO: &str = "insert into repos (name, github) values ('r', 'o/r')";
const BUG: &str = "insert into bugs (repo_id, issue_number, title, state) \
                   select id, 1, 't', 'recorded' from repos";

async fn run(db: &TestDb, hash: &str, pu: Option<f64>, hours_ago: f64) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage, started_at) \
         select id, 'fix', $1, 'succeeded', $2, now() - make_interval(secs => $3) from bugs",
    )
    .bind(hash)
    .bind(pu)
    .bind(hours_ago * 3600.0)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn sys38_window_sums_runs_of_the_last_five_hours() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert_eq!((w.used_pu, w.frees_at.is_none()), (0.0, true));
    assert!(!w.held());

    run(&db, "a", Some(1.0), 6.0).await; // outside the window
    run(&db, "b", Some(0.9), 4.0).await;
    run(&db, "c", Some(0.8), 1.0).await;
    run(&db, "d", None, 0.1).await; // in flight: no usage yet
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert!((w.used_pu - 1.7).abs() < 1e-9, "{w:?}");
    assert!(w.held());
    let at = w.frees_at.expect("oldest run in the window");
    assert_eq!(at.len(), 5, "{at}");
    db.drop().await;
}
