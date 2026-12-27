//! An approval across the queue's own renumbering (bug #173).

mod common;

use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, QueueForge, RunOpts, RunReport, run_repo};
use common::TestDb;
use std::time::Duration;

const CONFIG: &str = "ask = [\"crates/*/migrations/**\", \"deploy/**\"]\nchecks = [\"rust\"]\n";
const DIR: &str = "crates/b42-store/migrations";
const LIST: &str = "deploy/migrations.txt";

fn file(path: String, blob: &str) -> ChangedFile {
    ChangedFile {
        path,
        previous: None,
        blob: Some(blob.into()),
    }
}

fn migration(name: &str, blob: &str) -> ChangedFile {
    file(format!("{DIR}/{name}"), blob)
}

fn pr(head: &str, files: Vec<ChangedFile>) -> FakePr {
    let mut p = FakePr::new(head);
    p.files = files;
    p
}

async fn run(db: &TestDb, f: &FakeForge) -> RunReport {
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    };
    run_repo(&db.pool, f, "demo", &opts).await.unwrap()
}

/// (id, title) of the open items.
async fn open_items(db: &TestDb) -> Vec<(i64, String)> {
    sqlx::query_as("select id, title from inbox_items where answer is null order by id")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn bug173_the_queue_carries_an_approval_over_its_renumbering_but_not_over_new_sql() {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    for n in 1..=3 {
        db.exec(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             select id, {n}, '', 'queued' from repos where name = 'demo'"
        ))
        .await
        .unwrap();
    }
    // The fake's content of an unknown blob is the blob's name.
    let list = file(LIST.into(), "apply 0040_usage_limit.sql\n");
    let f = FakeForge::with([
        (
            1,
            pr("h1", vec![migration("0040_story_left_out.sql", "m1")]),
        ),
        (
            2,
            pr("h2", vec![migration("0040_usage_limit.sql", "m2"), list]),
        ),
        (3, pr("h3", vec![migration("0040_roadmap.sql", "m3")])),
    ]);
    f.set_config(CONFIG);
    assert_eq!(run(&db, &f).await.asked, 3);
    for (id, _) in open_items(&db).await {
        b42_inbox::store::answer(&db.pool, id, "approve", None)
            .await
            .unwrap();
    }
    // The third's SQL changes after the owner's word; its number is taken too.
    f.with_pr(3, |p| p.files[0].blob = Some("changed".into()));

    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.failed, r.asked), (2, 0, 1));

    // The second: renumbered, the protected file rewritten, merged without a second ask.
    let second = f.pr_state(2);
    assert!(second.merged.is_some());
    assert_eq!(second.files[0], migration("0041_usage_limit.sql", "m2"));
    assert_eq!(second.files[1].path, LIST);
    let blob = second.files[1].blob.as_deref().unwrap();
    assert_eq!(
        f.blob("o/demo", blob).await.unwrap(),
        b"apply 0041_usage_limit.sql\n"
    );

    // The third: renumbered as well, but what the owner approved is not what is there.
    let third = f.pr_state(3);
    assert!(third.merged.is_none());
    assert_eq!(
        third.files,
        [migration("0042_roadmap.sql", "changed")],
        "main has 0040 and 0041"
    );
    let open = open_items(&db).await;
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(open[0].1.starts_with("Protected paths in demo #3:"));
    let all: i64 = sqlx::query_scalar("select count(*) from inbox_items")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(all, 4, "one ask each, and one more for the changed SQL");
    db.drop().await;
}
