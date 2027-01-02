//! Protected paths and required checks in the queue (SYS-62, SYS-63).

mod common;

use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, RunOpts, RunReport, run_repo};
use common::TestDb;
use sqlx::PgPool;
use std::time::Duration;

const CONFIG: &str = "never = [\"secret/**\"]\nask = [\".github/**\"]\nchecks = [\"rust\"]\n";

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

async fn entry(pool: &PgPool, id: i64) -> (String, String) {
    sqlx::query_as("select state, detail from queue_entries where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// (id, subject, body, options) of the open items.
async fn items(pool: &PgPool) -> Vec<(i64, String, String, Vec<String>)> {
    sqlx::query_as(
        "select id, subject, body, options from inbox_items where answer is null order by id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn answer(pool: &PgPool, option: &str, note: Option<&str>) {
    let id = items(pool).await[0].0;
    b42_inbox::store::answer(pool, id, option, note)
        .await
        .unwrap();
}

fn file(path: &str, blob: &str) -> ChangedFile {
    ChangedFile {
        path: path.into(),
        previous: None,
        blob: Some(blob.into()),
    }
}

fn pr(branch: &str, files: Vec<ChangedFile>) -> FakePr {
    let mut p = FakePr::new("h1");
    p.head_ref = branch.into();
    p.files = files;
    p
}

fn forge(n: i32, p: FakePr) -> FakeForge {
    let f = FakeForge::with([(n, p)]);
    f.set_config(CONFIG);
    f
}

async fn run(db: &TestDb, f: &FakeForge) -> RunReport {
    run_repo(&db.pool, f, "demo", &opts()).await.unwrap()
}

#[tokio::test]
async fn sys62_a_protected_path_waits_for_the_owner_and_others_pass_it() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let b = add(&db.pool, 2).await;
    let f = FakeForge::with([
        (1, pr("bug/7", vec![file(".github/ci.yml", "b1")])),
        (2, {
            let mut p = pr("topic", vec![file("src/a.rs", "b2")]);
            p.head = "h2".into();
            p
        }),
    ]);
    f.set_config(CONFIG);
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.failed, r.asked), (1, 0, 1));
    assert_eq!(entry(&db.pool, b).await.0, "merged");
    let (state, detail) = entry(&db.pool, a).await;
    assert_eq!(state, "queued");
    assert!(detail.starts_with("waiting for the owner"), "{detail}");
    let open = items(&db.pool).await;
    assert_eq!(open.len(), 1);
    let (_, subject, body, options) = &open[0];
    assert_eq!(subject, "bug #7");
    assert_eq!(options, &["approve", "send back", "drop"]);
    for part in [
        "https://github.com/o/demo/pull/1",
        "- .github/ci.yml",
        "What it does.",
    ] {
        assert!(body.contains(part), "{body}");
    }
    // Unanswered: nothing happens, and no second item.
    let before = f.calls_starting("update").len();
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (0, 0));
    assert_eq!(f.calls_starting("update").len(), before);
    assert_eq!(items(&db.pool).await.len(), 1);
    // Approved: it merges.
    answer(&db.pool, "approve", None).await;
    assert_eq!(run(&db, &f).await.merged, 1);
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert!(f.calls().contains(&"read main bureau42.toml".to_owned()));
    db.drop().await;
}

#[tokio::test]
async fn sys62_sys64_a_deploy_holds_an_approved_entry_and_a_waiting_one_is_not_in_flight() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(1, pr("topic", vec![file(".github/ci.yml", "b1")]));
    run(&db, &f).await;
    // What a deploy waits for is `updating` and `checking`.
    assert_eq!(entry(&db.pool, a).await.0, "queued");
    answer(&db.pool, "approve", None).await;
    b42_store::hold::set(&db.pool, "abc").await.unwrap();
    assert_eq!(run(&db, &f).await.merged, 0);
    assert!(f.calls_starting("merge").is_empty());
    b42_store::hold::lift(&db.pool).await.unwrap();
    assert_eq!(run(&db, &f).await.merged, 1);
    db.drop().await;
}

#[tokio::test]
async fn sys62_an_approval_holds_only_while_the_protected_content_is_the_same() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(1, pr("topic", vec![file(".github/ci.yml", "b1")]));
    run(&db, &f).await;
    answer(&db.pool, "approve", None).await;
    f.with_pr(1, |p| p.files[0].blob = Some("b2".into()));
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (0, 1));
    assert!(f.calls_starting("merge").is_empty());
    // A new head with the same protected content (a rebase) needs no new answer: the head
    // changes while merging, the update moves it again.
    answer(&db.pool, "approve", None).await;
    f.with_pr(1, |p| p.head_changes_on_merge = 1);
    assert_eq!(run(&db, &f).await.merged, 1);
    assert_eq!(f.calls_starting("merge").len(), 2);
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    db.drop().await;
}

/// Bug #443: main changes another line of the protected file, and main is merged into the
/// branch. The pull request's own change of it is as approved, but the file's content is
/// not, so the owner is asked again: the same lines can act differently next to new code.
#[tokio::test]
async fn sys62_a_merge_of_main_that_changes_a_protected_file_asks_again() {
    // The fake forge takes a blob's name as its content.
    const BASE: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
    const OWN: &str = "a\nb\nc\nd\ne\nf\ng\nh\nown\nj\n";
    const MAIN: &str = "a\nmain\nc\nd\ne\nf\ng\nh\ni\nj\n";
    const MERGED: &str = "a\nmain\nc\nd\ne\nf\ng\nh\nown\nj\n";

    let db = setup().await;
    let change = |head: &str, blob: &str| {
        let mut p = pr("topic", vec![file(".github/ci.yml", blob)]);
        p.head = head.into();
        p
    };
    let f = FakeForge::with([
        (1, change("own", OWN)),
        (2, change("base", BASE)),
        (3, change("main", MAIN)),
    ]);
    f.set_config(CONFIG);
    // Main gets the file.
    add(&db.pool, 2).await;
    run(&db, &f).await;
    answer(&db.pool, "approve", None).await;
    assert_eq!(run(&db, &f).await.merged, 1);

    // Both changes wait for the owner; the other one is approved and merges first.
    let a = add(&db.pool, 1).await;
    add(&db.pool, 3).await;
    assert_eq!(run(&db, &f).await.asked, 2);
    let other = items(&db.pool).await[1].0;
    b42_inbox::store::answer(&db.pool, other, "approve", None)
        .await
        .unwrap();
    assert_eq!(run(&db, &f).await.merged, 1);

    // Approved, then main is merged into the branch.
    answer(&db.pool, "approve", None).await;
    f.with_pr(1, |p| p.files[0].blob = Some(MERGED.into()));
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (0, 1));
    assert_eq!(entry(&db.pool, a).await.0, "queued");
    assert!(f.calls_starting("merge 1 ").is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys62_a_merge_of_main_that_changes_no_protected_file_keeps_the_approval() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    add(&db.pool, 2).await;
    let mut other = pr("topic", vec![file("src/a.rs", "b2")]);
    other.head = "h2".into();
    let f = FakeForge::with([
        (1, pr("topic", vec![file(".github/ci.yml", "b1")])),
        (2, other),
    ]);
    f.set_config(CONFIG);
    // The protected change waits for the owner; the other one moves main.
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (1, 1));

    // Approved, then main is merged into the branch: a new head, the same protected file.
    answer(&db.pool, "approve", None).await;
    let before = f.pr_state(1).head;
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.asked), (1, 0));
    assert_ne!(f.pr_state(1).head, before);
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    db.drop().await;
}

#[tokio::test]
async fn sys62_a_removed_or_renamed_protected_file_counts() {
    let db = setup().await;
    add(&db.pool, 1).await;
    let renamed = ChangedFile {
        path: "old/ci.yml".into(),
        previous: Some(".github/ci.yml".into()),
        blob: Some("b1".into()),
    };
    let f = forge(1, pr("topic", vec![renamed]));
    assert_eq!(run(&db, &f).await.asked, 1);
    assert!(items(&db.pool).await[0].2.contains("- .github/ci.yml"));

    db.drop().await;

    let db = setup().await;
    add(&db.pool, 2).await;
    let mut gone = file(".github/x.yml", "");
    gone.blob = None;
    let f = forge(2, pr("topic", vec![gone]));
    assert_eq!(run(&db, &f).await.asked, 1);
    db.drop().await;
}

#[tokio::test]
async fn sys62_a_list_github_cut_asks() {
    let db = setup().await;
    add(&db.pool, 1).await;
    let mut p = pr("topic", vec![file("a", "1")]);
    p.complete = false;
    let f = FakeForge::with([(1, p)]);
    f.set_config("ask = [\".github/**\"]");
    assert_eq!(run(&db, &f).await.asked, 1);
    db.drop().await;
}

#[tokio::test]
async fn sys62_never_wins_and_another_base_is_refused() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(
        1,
        pr(
            "topic",
            vec![file("secret/k", "1"), file(".github/ci.yml", "2")],
        ),
    );
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(entry(&db.pool, a).await.1, "touches never paths: secret/k");
    assert!(items(&db.pool).await.is_empty());

    let b = add(&db.pool, 2).await;
    let mut p = pr("topic", vec![]);
    p.base = "other".into();
    let f = forge(2, p);
    assert_eq!(run(&db, &f).await.failed, 1);
    assert!(entry(&db.pool, b).await.1.contains("targets other"));
    db.drop().await;
}

#[tokio::test]
async fn sys62_send_back_and_drop_end_the_entry() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(1, pr("topic", vec![file(".github/ci.yml", "b1")]));
    run(&db, &f).await;
    answer(&db.pool, "send back", Some("keep the job")).await;
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(
        entry(&db.pool, a).await,
        (
            "failed".into(),
            "sent back by the owner: keep the job".into()
        )
    );
    assert!(f.calls_starting("close").is_empty());

    let b = add(&db.pool, 1).await;
    // The same content, queued again: a `send back` is no approval.
    assert_eq!(run(&db, &f).await.asked, 1);
    answer(&db.pool, "drop", None).await;
    assert_eq!(run(&db, &f).await.failed, 1);
    assert_eq!(entry(&db.pool, b).await.1, "dropped by the owner");
    assert_eq!(f.calls_starting("close").len(), 1);
    assert!(f.calls_starting("merge").is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys62_a_waiting_pull_request_closed_by_hand_closes_its_item() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = forge(1, pr("topic", vec![file(".github/ci.yml", "b1")]));
    run(&db, &f).await;
    f.with_pr(1, |p| p.closed = true);
    run(&db, &f).await;
    assert_eq!(entry(&db.pool, a).await.0, "failed");
    assert!(items(&db.pool).await.is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys63_required_checks_hold_on_lane_branches_only() {
    let db = setup().await;
    for (n, branch, want) in [
        (1, "bug/1", " +rust"),
        (2, "story/2/a", " +rust"),
        (3, "accept/3", " +rust"),
        (4, "feature/4", ""),
    ] {
        add(&db.pool, n).await;
        let f = forge(n, pr(branch, vec![]));
        assert_eq!(run(&db, &f).await.merged, 1);
        let checks = f.calls_starting("checks");
        assert_eq!(checks, [format!("checks {}{want}", f.pr_state(n).head)]);
    }
    db.drop().await;
}

#[tokio::test]
async fn sys62_an_invalid_policy_merges_nothing() {
    let db = setup().await;
    add(&db.pool, 1).await;
    let f = FakeForge::with([(1, pr("topic", vec![]))]);
    f.set_config("ask = 3");
    assert_eq!(run(&db, &f).await.failed, 1);
    assert!(f.calls_starting("merge").is_empty());
    db.drop().await;
}
