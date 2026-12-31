//! Queue gates for F179's undo and keep branches.

mod common;

use b42_inbox::diff_fingerprint;
use b42_inbox::store::{answer, answer_as_bureau42};
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, CheckStatus, RunOpts, RunReport, run_repo};
use common::TestDb;
use std::time::Duration;

const PATH: &str = "crates/b42-queue/src/engine.rs";
const ASK: &str = "ask = [\"crates/b42-queue/**\"]\nchecks = [\"rust\"]\n";

async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/r')")
        .await
        .unwrap();
    db
}

async fn add(db: &TestDb, pr: i32, branch: &str) -> i64 {
    sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         select id, $1, $2, 'queued' from repos where name = 'demo' returning id",
    )
    .bind(pr)
    .bind(branch)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

async fn run(db: &TestDb, forge: &FakeForge) -> RunReport {
    run_repo(
        &db.pool,
        forge,
        "demo",
        &RunOpts {
            poll: Duration::from_millis(15),
            timeout: Duration::from_secs(3),
        },
    )
    .await
    .unwrap()
}

fn pr(branch: &str, head: &str) -> FakePr {
    let mut pr = FakePr::new(head);
    pr.head_ref = branch.into();
    pr.behind = false;
    pr
}

fn protected_pr(branch: &str) -> FakePr {
    let mut pr = pr(branch, "protected-head");
    pr.files = vec![ChangedFile {
        path: PATH.into(),
        previous: None,
        blob: Some("protected-blob".into()),
    }];
    pr
}

async fn ask_item(db: &TestDb, entry: i64) -> i64 {
    sqlx::query_scalar("select ask_item_id from queue_entries where id = $1")
        .bind(entry)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn approve_as_bureau42(db: &TestDb, item: i64, thing: &str) -> i64 {
    let mut conn = db.pool.acquire().await.unwrap();
    answer_as_bureau42(&mut conn, item, "approve", None)
        .await
        .unwrap();
    drop(conn);
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer,
                                     why, undo, critical, fingerprint)
         values (1, $1, 'protected-path', $2, 'Protected paths', 'approve',
                 'Tests cover it', 'Revert it', true, $3) returning number",
    )
    .bind(item)
    .bind(thing)
    .bind(diff_fingerprint(&[(PATH, Some("protected-blob"))]))
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

async fn wait_for_checks(forge: &FakeForge) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while forge.calls_starting("checks").is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the queue starts checking the head");
}

async fn waits_for_required_checks(prefix: &str) {
    let db = db().await;
    let branch = format!("{prefix}/91");
    let entry = add(&db, 37, &branch).await;
    let mut pull = pr(&branch, "waiting-head");
    pull.checks = [CheckStatus::Pending].into();
    let forge = FakeForge::with([(37, pull)]);
    forge.set_config("checks = [\"rust\", \"lint\"]\n");

    let observe = async {
        wait_for_checks(&forge).await;
        let state: String = sqlx::query_scalar("select state from queue_entries where id = $1")
            .bind(entry)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(state, "checking");
        assert!(
            forge.calls_starting("merge").is_empty(),
            "CI is still pending"
        );
        forge.with_pr(37, |pr| pr.checks = [CheckStatus::Success].into());
    };
    let (report, ()) = tokio::join!(run(&db, &forge), observe);

    assert_eq!(report.merged, 1);
    let checks = forge.calls_starting("checks");
    assert!(checks.len() >= 2, "{checks:?}");
    for call in checks {
        let args: Vec<_> = call.split_whitespace().collect();
        assert_eq!(&args[..2], ["checks", "waiting-head"]);
        assert_eq!(args.len(), 4, "{call}");
        assert!(args.contains(&"+rust") && args.contains(&"+lint"), "{call}");
    }
    db.drop().await;
}

#[tokio::test]
async fn an_undo_queue_entry_waits_for_the_configured_required_checks() {
    waits_for_required_checks("undo").await;
}

#[tokio::test]
async fn a_keep_queue_entry_waits_for_the_configured_required_checks() {
    waits_for_required_checks("keep").await;
}

#[test]
fn undo_and_keep_pushes_trigger_lane_ci_and_skip_duplicate_same_repository_pr_ci() {
    let lanes = include_str!("../../../.github/workflows/lanes.yml");
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let missing: Vec<_> = ["undo", "keep"]
        .into_iter()
        .filter(|prefix| {
            let push = format!("{prefix}/**");
            let pr = format!("startsWith(github.head_ref, '{prefix}/')");
            !lanes
                .lines()
                .any(|line| line.split('#').next().unwrap().contains(&push))
                || !ci
                    .lines()
                    .any(|line| line.split('#').next().unwrap().contains(&pr))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "new lane branches missing from CI filters: {missing:?}"
    );
}

async fn record_retry_of_queued_bug(db: &TestDb, held: i64) -> i64 {
    let bug: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state, queue_entry_id)
         select id, 219, 'A bug', 'queued', $1 from repos returning id",
    )
    .bind(held)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options)
         values ('exception', 'bug #219', 'Retry this bug', array['retry','drop']) returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    answer_as_bureau42(&mut conn, item, "retry", None)
        .await
        .unwrap();
    drop(conn);
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer,
                                     why, undo, critical)
         values (1, $1, 'retry', $2, 'Retry this bug', 'retry',
                 'The failure was temporary', 'Stop the run', false) returning number",
    )
    .bind(item)
    .bind(format!("bug {bug}"))
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_thing_with_an_open_undo_starts_no_merge_and_does_not_hold_up_another_thing() {
    let db = db().await;
    let held = add(&db, 12, "bug/219").await;
    add(&db, 13, "bug/220").await;
    let forge = FakeForge::with([
        (12, pr("bug/219", "held-head")),
        (13, pr("bug/220", "unrelated-head")),
    ]);
    let decision = record_retry_of_queued_bug(&db, held).await;
    b42_auto::review::undo(&db.pool, decision).await.unwrap();

    run(&db, &forge).await;

    assert!(
        forge.pr_state(12).merged.is_none(),
        "the undone work must not merge"
    );
    assert!(forge.pr_state(13).merged.is_some());
    db.drop().await;
}

#[tokio::test]
async fn an_undo_requested_while_ci_is_pending_prevents_the_merge() {
    let db = db().await;
    let held = add(&db, 12, "bug/219").await;
    let decision = record_retry_of_queued_bug(&db, held).await;
    let mut pull = pr("bug/219", "checking-head");
    pull.checks = [CheckStatus::Pending].into();
    let forge = FakeForge::with([(12, pull)]);

    let request = async {
        wait_for_checks(&forge).await;
        b42_auto::review::undo(&db.pool, decision).await.unwrap();
        forge.with_pr(12, |pr| pr.checks = [CheckStatus::Success].into());
    };
    let (report, ()) = tokio::join!(run(&db, &forge), request);

    assert_eq!(report.merged, 0);
    assert!(forge.calls_starting("merge").is_empty());
    db.drop().await;
}

#[tokio::test]
async fn a_protected_keep_pr_needs_required_checks_and_owner_approval() {
    let db = db().await;
    let entry = add(&db, 37, "keep/91").await;
    let forge = FakeForge::with([(37, protected_pr("keep/91"))]);
    forge.set_config(ASK);

    let report = run(&db, &forge).await;
    let item = ask_item(&db, entry).await;
    let (body, current, options): (String, Option<String>, Vec<String>) =
        sqlx::query_as("select body, answer, options from inbox_items where id = $1")
            .bind(item)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!((report.asked, report.merged, current), (1, 0, None));
    assert!(body.contains(PATH), "{body}");
    assert!(options.iter().any(|o| o == "approve"));
    // The branch is governed by both SYS-62 and SYS-63.
    assert_eq!(
        forge.calls_starting("checks"),
        ["checks protected-head +rust"]
    );
    answer(&db.pool, item, "approve", None).await.unwrap();
    assert_eq!(run(&db, &forge).await.merged, 1);
    db.drop().await;
}

#[tokio::test]
async fn an_undo_request_in_any_state_invalidates_an_earlier_bureau42_approval_of_the_same_files() {
    for state in ["requested", "reverting", "done", "failed"] {
        let db = db().await;
        let old = add(&db, 12, "topic").await;
        let forge = FakeForge::with([(12, protected_pr("topic"))]);
        forge.set_config(ASK);
        assert_eq!(run(&db, &forge).await.asked, 1);
        let old_item = ask_item(&db, old).await;
        let decision = approve_as_bureau42(&db, old_item, "bug 219").await;
        b42_auto::review::undo(&db.pool, decision).await.unwrap();

        // Isolate the undo request from the review marker. The lookup must honor the
        // request itself in every state, even if the separate marker is missing.
        sqlx::query("update auto_decisions set review = null where number = $1")
            .bind(decision)
            .execute(&db.pool)
            .await
            .unwrap();
        sqlx::query("update auto_undos set state = $2 where decision = $1")
            .bind(decision)
            .bind(state)
            .execute(&db.pool)
            .await
            .unwrap();
        sqlx::query("update queue_entries set state = 'cancelled' where id = $1")
            .bind(old)
            .execute(&db.pool)
            .await
            .unwrap();
        let new = add(&db, 12, "topic").await;
        let report = run(&db, &forge).await;

        assert_eq!(
            (report.merged, report.asked),
            (0, 1),
            "undo in state {state}"
        );
        let new_item = ask_item(&db, new).await;
        assert_ne!(
            new_item, old_item,
            "the same protected files need a fresh answer"
        );
        let (body, answer): (String, Option<String>) =
            sqlx::query_as("select body, answer from inbox_items where id = $1")
                .bind(new_item)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert!(body.contains(PATH), "{body}");
        assert_eq!(answer, None);
        assert!(forge.pr_state(12).merged.is_none());
        db.drop().await;
    }
}
