//! Migration numbers in the merge queue (bug #173).

mod common;

use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, RunOpts, RunReport, run_repo};
use common::TestDb;
use std::time::Duration;

const CONFIG: &str = "ask = [\"crates/*/migrations/**\"]\nchecks = [\"rust\"]\n";
const DIR: &str = "crates/b42-store/migrations";

async fn setup(prs: &[i32]) -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    for pr in prs {
        db.exec(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             select id, {pr}, '', 'queued' from repos where name = 'demo'"
        ))
        .await
        .unwrap();
    }
    db
}

fn migration(name: &str, blob: &str) -> ChangedFile {
    ChangedFile {
        path: format!("{DIR}/{name}"),
        previous: None,
        blob: Some(blob.into()),
    }
}

fn pr(head: &str, name: &str, blob: &str) -> FakePr {
    let mut p = FakePr::new(head);
    p.files = vec![migration(name, blob)];
    p
}

async fn run(db: &TestDb, f: &FakeForge) -> RunReport {
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    };
    run_repo(&db.pool, f, "demo", &opts).await.unwrap()
}

async fn open_items(db: &TestDb) -> Vec<i64> {
    sqlx::query_scalar("select id from inbox_items where answer is null order by id")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

async fn approve_all(db: &TestDb) {
    for id in open_items(db).await {
        b42_inbox::store::answer(&db.pool, id, "approve", None)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn bug173_the_later_migration_with_a_taken_number_gets_the_next_free_one() {
    let db = setup(&[1, 2]).await;
    let f = FakeForge::with([
        (1, pr("h1", "0040_story_left_out.sql", "m1")),
        (2, pr("h2", "0040_usage_limit.sql", "m2")),
    ]);
    f.set_config(CONFIG);
    assert_eq!(run(&db, &f).await.asked, 2);
    approve_all(&db).await;

    let r = run(&db, &f).await;
    let second = f.pr_state(2);
    assert_eq!(
        second.files,
        [migration("0041_usage_limit.sql", "m2")],
        "main has number 0040 after the first merge"
    );
    assert_eq!((r.merged, r.failed, r.asked), (2, 0, 0));
    assert!(open_items(&db).await.is_empty());
    let checked = format!("checks {}", second.head);
    assert!(f.calls().contains(&checked), "{:?}", f.calls());
    db.drop().await;
}

#[tokio::test]
async fn bug173_an_approval_survives_a_new_number_but_not_new_sql() {
    let db = setup(&[1, 2]).await;
    let f = FakeForge::with([
        (1, pr("h1", "0040_usage_limit.sql", "m1")),
        (2, pr("h2", "0050_roadmap.sql", "m2")),
    ]);
    f.set_config(CONFIG);
    assert_eq!(run(&db, &f).await.asked, 2);
    approve_all(&db).await;
    // The first only changes its number; the second changes its SQL too.
    f.with_pr(1, |p| {
        p.files = vec![migration("0041_usage_limit.sql", "m1")]
    });
    f.with_pr(2, |p| {
        p.files = vec![migration("0051_roadmap.sql", "changed")]
    });

    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.failed, r.asked), (1, 0, 1));
    assert!(f.pr_state(1).merged.is_some());
    assert!(f.pr_state(2).merged.is_none());
    db.drop().await;
}
