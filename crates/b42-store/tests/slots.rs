//! The bug slots of a repository (ADR-0083, SYS-221): the cap and what counts
//! as a taken slot (arc42 05 "Bug slots").

use b42_store::slots;
use sqlx::PgConnection;
use sqlx::pool::PoolConnection;
use sqlx::postgres::Postgres;

mod common;
use common::TestDb;

/// A schema with the repositories `demo` and `other`; `demo` has the bugs #1,
/// #2 and #3, `other` the bug #9.
async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo'), ('other', 'o/other')")
        .await
        .unwrap();
    for (repo, issue) in [("demo", 1), ("demo", 2), ("demo", 3), ("other", 9)] {
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, $2, 't', 'recorded' from repos where name = $1",
        )
        .bind(repo)
        .bind(issue)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    db
}

async fn repo_id(db: &TestDb, name: &str) -> i64 {
    sqlx::query_scalar("select id from repos where name = $1")
        .bind(name)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn conn(db: &TestDb) -> PoolConnection<Postgres> {
    db.pool.acquire().await.unwrap()
}

/// A step run of the bug with `issue` (issue numbers of `db()` are unique).
async fn run(c: &mut PgConnection, issue: i32, step: &str, status: &str, bug_slot: bool) {
    let done = sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, bug_slot) \
         select id, $2, gen_random_uuid()::text, $3, $4 from bugs where issue_number = $1",
    )
    .bind(issue)
    .bind(step)
    .bind(status)
    .bind(bug_slot)
    .execute(c)
    .await
    .unwrap();
    assert_eq!(done.rows_affected(), 1);
}

/// End the run in flight of the bug with `issue`.
async fn end(c: &mut PgConnection, issue: i32, status: &str) {
    let done = sqlx::query(
        "update step_runs set status = $2 where status = 'running' \
         and bug_id = (select id from bugs where issue_number = $1)",
    )
    .bind(issue)
    .bind(status)
    .execute(c)
    .await
    .unwrap();
    assert_eq!(done.rows_affected(), 1);
}

#[tokio::test]
async fn sys221_the_stored_cap_is_two_until_written() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let mut c = conn(&db).await;
    assert_eq!(slots::cap(&mut c, demo).await.unwrap(), 2);
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_a_written_cap_is_read_back_for_that_repository_only() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let other = repo_id(&db, "other").await;
    let mut c = conn(&db).await;
    for cap in [5, 1, 3] {
        slots::set_cap(&mut c, demo, cap).await.unwrap();
        assert_eq!(slots::cap(&mut c, demo).await.unwrap(), cap);
        assert_eq!(slots::cap(&mut c, other).await.unwrap(), 2);
    }
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_running_bug_slot_runs_of_the_repository_are_counted() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let other = repo_id(&db, "other").await;
    let mut c = conn(&db).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    run(&mut c, 1, "reproduce", "running", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 1);
    run(&mut c, 2, "fix", "running", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 2);
    assert_eq!(slots::taken(&mut c, other).await.unwrap(), 0);
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_ended_runs_do_not_count() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let mut c = conn(&db).await;
    run(&mut c, 1, "reproduce", "succeeded", true).await;
    run(&mut c, 2, "fix", "failed", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    run(&mut c, 1, "fix", "running", true).await;
    run(&mut c, 3, "reproduce", "running", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 2);
    end(&mut c, 1, "succeeded").await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 1);
    end(&mut c, 3, "failed").await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_runs_without_bug_slot_do_not_count() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let mut c = conn(&db).await;
    slots::set_cap(&mut c, demo, 1).await.unwrap();
    // By hand, and a deciding run of auto mode, which belongs to no bug.
    run(&mut c, 1, "fix", "running", false).await;
    sqlx::query(
        "insert into step_runs (step, input_hash, status) values ('decide', 'h', 'running')",
    )
    .execute(&mut *c)
    .await
    .unwrap();
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    assert!(slots::free(&mut c, demo).await.unwrap());
    run(&mut c, 2, "fix", "running", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 1);
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_other_repositories_runs_do_not_count() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let other = repo_id(&db, "other").await;
    let mut c = conn(&db).await;
    slots::set_cap(&mut c, demo, 1).await.unwrap();
    run(&mut c, 9, "reproduce", "running", true).await;
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    assert!(slots::free(&mut c, demo).await.unwrap());
    assert_eq!(slots::taken(&mut c, other).await.unwrap(), 1);
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_a_slot_is_free_while_fewer_than_the_cap_are_taken() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let mut c = conn(&db).await;
    // The cap of 2 that was never written.
    assert!(slots::free(&mut c, demo).await.unwrap());
    run(&mut c, 1, "reproduce", "running", true).await;
    assert!(slots::free(&mut c, demo).await.unwrap());
    run(&mut c, 2, "reproduce", "running", true).await;
    assert!(!slots::free(&mut c, demo).await.unwrap());
    slots::set_cap(&mut c, demo, 3).await.unwrap();
    assert!(slots::free(&mut c, demo).await.unwrap());
    // A lowered cap: more slots taken than it allows, and the runs go on.
    slots::set_cap(&mut c, demo, 1).await.unwrap();
    assert!(!slots::free(&mut c, demo).await.unwrap());
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 2);
    end(&mut c, 1, "succeeded").await;
    assert!(!slots::free(&mut c, demo).await.unwrap());
    end(&mut c, 2, "succeeded").await;
    assert!(slots::free(&mut c, demo).await.unwrap());
    drop(c);
    db.drop().await;
}

#[tokio::test]
async fn sys221_the_slots_are_judged_on_the_transaction_the_caller_gives() {
    let db = db().await;
    let demo = repo_id(&db, "demo").await;
    let mut tx = db.pool.begin().await.unwrap();
    slots::set_cap(&mut tx, demo, 1).await.unwrap();
    run(&mut tx, 1, "reproduce", "running", true).await;
    assert_eq!(slots::cap(&mut tx, demo).await.unwrap(), 1);
    assert_eq!(slots::taken(&mut tx, demo).await.unwrap(), 1);
    assert!(!slots::free(&mut tx, demo).await.unwrap());

    // Not committed: no other connection sees it.
    let mut c = conn(&db).await;
    assert_eq!(slots::cap(&mut c, demo).await.unwrap(), 2);
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);

    tx.rollback().await.unwrap();
    assert_eq!(slots::cap(&mut c, demo).await.unwrap(), 2);
    assert_eq!(slots::taken(&mut c, demo).await.unwrap(), 0);
    drop(c);
    db.drop().await;
}
