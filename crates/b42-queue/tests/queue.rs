mod common;

use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{CheckStatus, ExitError, RunOpts, run_repo};
use common::TestDb;
use sqlx::PgPool;
use std::time::Duration;

fn opts() -> RunOpts {
    RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    }
}

async fn setup() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db
}

async fn add(pool: &PgPool, pr: i32) -> i64 {
    sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         select id, $1, '', 'queued' from repos where name = 'demo' returning id",
    )
    .bind(pr)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn entry(pool: &PgPool, id: i64) -> (String, Option<String>, String) {
    sqlx::query_as("select state, merged_sha, detail from queue_entries where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn code(e: &anyhow::Error) -> Option<i32> {
    e.downcast_ref::<ExitError>().map(|x| x.code)
}

#[tokio::test]
async fn sys6_merges_serially_oldest_first() {
    let db = setup().await;
    let (a, b) = (add(&db.pool, 11).await, add(&db.pool, 12).await);
    let f = FakeForge::with([(11, FakePr::new("h11")), (12, FakePr::new("h12"))]);
    let r = run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!((r.merged, r.failed), (2, 0));
    let calls = f.calls();
    let pos = |p: &str| calls.iter().position(|c| c.starts_with(p)).unwrap();
    assert!(pos("merge 11") < pos("update 12"), "{calls:?}");
    assert!(pos("update 11") < pos("checks h11-u"));
    // The second PR was merged on the head after its own update.
    assert!(f.calls_starting("merge 12")[0].contains("-u"));
    let (s1, m1, _) = entry(&db.pool, a).await;
    let (s2, m2, _) = entry(&db.pool, b).await;
    assert_eq!((s1.as_str(), s2.as_str()), ("merged", "merged"));
    assert_ne!(m1.unwrap(), m2.unwrap());
    db.drop().await;
}

#[tokio::test]
async fn sys6_conflict_fails_with_detail() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let mut p = FakePr::new("h1");
    p.conflict = true;
    let f = FakeForge::with([(1, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    let (s, m, d) = entry(&db.pool, a).await;
    assert_eq!(
        (s.as_str(), m, d.as_str()),
        ("failed", None, "conflict with main")
    );
    assert!(f.calls_starting("merge").is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys6_failing_check_fails_and_next_entry_merges() {
    let db = setup().await;
    let (a, b) = (add(&db.pool, 1).await, add(&db.pool, 2).await);
    let mut bad = FakePr::new("h1");
    bad.checks = [CheckStatus::Failure(vec!["lint".into(), "test".into()])].into();
    let f = FakeForge::with([(1, bad), (2, FakePr::new("h2"))]);
    let r = run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!((r.merged, r.failed), (1, 1));
    let (s, _, d) = entry(&db.pool, a).await;
    assert_eq!(s, "failed");
    assert_eq!(d, "checks failed: lint, test");
    assert_eq!(entry(&db.pool, b).await.0, "merged");
    db.drop().await;
}

#[tokio::test]
async fn sys6_pending_checks_then_success_merges() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let mut p = FakePr::new("h1");
    p.checks = [
        CheckStatus::Pending,
        CheckStatus::Pending,
        CheckStatus::Success,
    ]
    .into();
    let f = FakeForge::with([(1, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert_eq!(f.calls_starting("checks").len(), 3);
    db.drop().await;
}

#[tokio::test]
async fn sys6_checks_that_stay_pending_time_out() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let mut p = FakePr::new("h1");
    p.checks = [CheckStatus::Pending].into();
    let f = FakeForge::with([(1, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    let (s, _, d) = entry(&db.pool, a).await;
    assert_eq!(s, "failed");
    assert!(d.starts_with("timed out"), "{d}");
    db.drop().await;
}

#[tokio::test]
async fn sys6_head_changed_during_checking_updates_again_once() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let mut p = FakePr::new("h1");
    p.head_changes_on_merge = 1;
    let f = FakeForge::with([(1, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert_eq!(f.calls_starting("update").len(), 2);
    assert_eq!(f.calls_starting("merge").len(), 2);

    let b = add(&db.pool, 2).await;
    let mut p = FakePr::new("h2");
    p.head_changes_on_merge = 2;
    let f = FakeForge::with([(2, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    let (s, _, d) = entry(&db.pool, b).await;
    assert_eq!(s, "failed");
    assert!(d.contains("head changed"), "{d}");
    db.drop().await;
}

#[tokio::test]
async fn sys6_closed_pull_request_fails() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let mut p = FakePr::new("h1");
    p.closed = true;
    let f = FakeForge::with([(1, p)]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!(entry(&db.pool, a).await.2, "pull request is closed");
    db.drop().await;
}

#[tokio::test]
async fn sys6_one_open_entry_per_pr() {
    let db = setup().await;
    add(&db.pool, 1).await;
    let dup = db
        .exec(
            "insert into queue_entries (repo_id, pr_number, branch, state)
               select id, 1, '', 'queued' from repos",
        )
        .await;
    assert!(dup.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys6_second_run_on_same_repo_is_refused() {
    let db = setup().await;
    let id: i64 = sqlx::query_scalar("select id from repos")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let mut held = db.pool.acquire().await.unwrap();
    let got: bool = sqlx::query_scalar(
        "select pg_try_advisory_lock(hashtext(current_schema() || ':queue'), $1)",
    )
    .bind(id as i32)
    .fetch_one(&mut *held)
    .await
    .unwrap();
    assert!(got);
    let f = FakeForge::default();
    let e = run_repo(&db.pool, &f, "demo", &opts()).await.unwrap_err();
    assert_eq!(code(&e), Some(5));
    drop(held.detach());
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn sys14_recovery_of_entry_already_merged_does_not_merge_twice() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    db.exec("update queue_entries set state = 'checking'")
        .await
        .unwrap();
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    f.mark_merged(1, "abc123");
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    let (s, m, _) = entry(&db.pool, a).await;
    assert_eq!((s.as_str(), m.as_deref()), ("merged", Some("abc123")));
    assert!(f.calls_starting("merge").is_empty());
    assert!(f.calls_starting("update").is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys14_recovery_of_unmerged_entry_requeues_then_merges() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    db.exec("update queue_entries set state = 'checking'")
        .await
        .unwrap();
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert_eq!(f.calls_starting("merge").len(), 1);
    db.drop().await;
}

#[tokio::test]
async fn sys6_unknown_repo_is_exit_2() {
    let db = setup().await;
    let e = run_repo(&db.pool, &FakeForge::default(), "nope", &opts())
        .await
        .unwrap_err();
    assert_eq!(code(&e), Some(2));
    db.drop().await;
}

#[tokio::test]
async fn sys64_a_deploy_holds_new_merges() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    b42_store::hold::set(&db.pool, "abc").await.unwrap();
    let r = run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!((r.merged, r.failed), (0, 0));
    assert_eq!(entry(&db.pool, a).await.0, "queued");
    assert!(f.calls().is_empty(), "{:?}", f.calls());
    b42_store::hold::lift(&db.pool).await.unwrap();
    let r = run_repo(&db.pool, &f, "demo", &opts()).await.unwrap();
    assert_eq!(r.merged, 1);
    db.drop().await;
}
