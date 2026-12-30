//! bureau42's answers in the queue (F179): its refusal is named as its own, and
//! its approval of a protected path holds only for the diff it judged
//! (ADR-0035 point 7).

mod common;

use b42_inbox::diff_fingerprint;
use b42_inbox::store::{answer, answer_as_bureau42};
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, RunOpts, RunReport, run_repo};
use common::TestDb;
use sqlx::PgPool;
use std::time::Duration;

const CONFIG: &str = "ask = [\".github/**\"]\n";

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

async fn detail(pool: &PgPool, id: i64) -> (String, String) {
    sqlx::query_as("select state, detail from queue_entries where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn open_item(pool: &PgPool) -> i64 {
    sqlx::query_scalar("select id from inbox_items where answer is null")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The record of a decision, as the pass of auto mode writes it. Returns its number.
async fn record(
    pool: &PgPool,
    item: i64,
    option: &str,
    fingerprint: Option<&str>,
    review: Option<&str>,
) -> i64 {
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, \
         undo, critical, fingerprint, review) \
         values (1, $1, 'protected', 't', 'a', $2, 'w', 'u', true, $3, $4) returning number",
    )
    .bind(item)
    .bind(option)
    .bind(fingerprint)
    .bind(review)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// bureau42 answers the open item and records it.
async fn bureau42(
    pool: &PgPool,
    option: &str,
    note: Option<&str>,
    fingerprint: Option<&str>,
    review: Option<&str>,
) -> i64 {
    let item = open_item(pool).await;
    let mut conn = pool.acquire().await.unwrap();
    answer_as_bureau42(&mut conn, item, option, note)
        .await
        .unwrap();
    drop(conn);
    record(pool, item, option, fingerprint, review).await
}

fn file(path: &str, blob: &str) -> ChangedFile {
    ChangedFile {
        path: path.into(),
        previous: None,
        blob: Some(blob.into()),
    }
}

fn forge(n: i32) -> FakeForge {
    let mut p = FakePr::new("h1");
    p.files = vec![file(".github/ci.yml", "b1"), file("src/a.rs", "a1")];
    let f = FakeForge::with([(n, p)]);
    f.set_config(CONFIG);
    f
}

fn judged(unprotected: &str) -> String {
    diff_fingerprint(&[
        (".github/ci.yml", Some("b1")),
        ("src/a.rs", Some(unprotected)),
    ])
}

async fn run(db: &TestDb, f: &FakeForge) -> RunReport {
    run_repo(
        &db.pool,
        f,
        "demo",
        &RunOpts {
            poll: Duration::from_millis(5),
            timeout: Duration::from_millis(100),
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn sys95_the_queues_refusal_names_who_sent_the_pull_request_back() {
    let db = setup().await;
    let f = forge(1);
    // A record before, so that a decision's number is not its item's by chance.
    record(&db.pool, 9999, "approve", None, None).await;

    let a = add(&db.pool, 1).await;
    run(&db, &f).await;
    let n = bureau42(&db.pool, "send back", Some("keep the job"), None, None).await;
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(
        detail(&db.pool, a).await,
        (
            "failed".into(),
            format!(
                "sent back by bureau42 in auto mode, unconfirmed (ASSUMPTION), decision {n}: \
                 keep the job"
            )
        )
    );

    // Kept by the owner, it reads as the owner's.
    let b = add(&db.pool, 1).await;
    run(&db, &f).await;
    bureau42(
        &db.pool,
        "send back",
        Some("keep the job"),
        None,
        Some("kept"),
    )
    .await;
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(
        detail(&db.pool, b).await.1,
        "sent back by the owner: keep the job"
    );

    let c = add(&db.pool, 1).await;
    run(&db, &f).await;
    answer(
        &db.pool,
        open_item(&db.pool).await,
        "send back",
        Some("keep the job"),
    )
    .await
    .unwrap();
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(
        detail(&db.pool, c).await.1,
        "sent back by the owner: keep the job"
    );
    db.drop().await;
}

#[tokio::test]
async fn sys94_a_changed_unprotected_file_makes_a_bureau42_approval_ask_again() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(1);
    assert_eq!(run(&db, &f).await.asked, 1);
    bureau42(&db.pool, "approve", None, Some(&judged("a1")), None).await;
    f.with_pr(1, |p| p.files[1].blob = Some("a2".into()));
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (0, 1));
    assert!(f.calls_starting("merge").is_empty());
    assert_eq!(detail(&db.pool, a).await.0, "queued");
    // Judged again, on the diff as it is now: it merges.
    bureau42(&db.pool, "approve", None, Some(&judged("a2")), None).await;
    assert_eq!(run(&db, &f).await.merged, 1);
    assert_eq!(detail(&db.pool, a).await.0, "merged");
    db.drop().await;

    // The owner's approval is judged as before: by the protected files only.
    let db = setup().await;
    add(&db.pool, 1).await;
    let f = forge(1);
    run(&db, &f).await;
    answer(&db.pool, open_item(&db.pool).await, "approve", None)
        .await
        .unwrap();
    f.with_pr(1, |p| p.files[1].blob = Some("a2".into()));
    assert_eq!(run(&db, &f).await.merged, 1);
    db.drop().await;
}

#[tokio::test]
async fn sys94_an_earlier_bureau42_approval_counts_for_the_same_diff_only() {
    for (now, merged, asked) in [("a1", 1, 0), ("a2", 0, 1)] {
        let db = setup().await;
        let a = add(&db.pool, 1).await;
        let f = forge(1);
        run(&db, &f).await;
        bureau42(&db.pool, "approve", None, Some(&judged("a1")), None).await;
        // That entry ends without a merge; the pull request is queued again.
        sqlx::query("update queue_entries set state = 'failed' where id = $1")
            .bind(a)
            .execute(&db.pool)
            .await
            .unwrap();
        add(&db.pool, 1).await;
        f.with_pr(1, |p| p.files[1].blob = Some(now.into()));
        let r = run(&db, &f).await;
        assert_eq!((r.merged, r.asked), (merged, asked), "{now}");
        db.drop().await;
    }
}

#[tokio::test]
async fn sys94_a_bureau42_approval_without_a_judged_diff_asks_again() {
    let db = setup().await;
    add(&db.pool, 1).await;
    let f = forge(1);
    run(&db, &f).await;
    bureau42(&db.pool, "approve", None, None, None).await;
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (0, 1));
    assert!(f.calls_starting("merge").is_empty());
    db.drop().await;
}
