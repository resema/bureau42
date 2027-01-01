//! Demo "review and undo" (F179 story `undo-bug`): the daemon's bug loop carries
//! out the undo of a bug that is already done.

mod common;

use b42_auto::review;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store;
use b42_bug::{Lane, Ports};
use b42_wire::daemon::run_lane;
use common::TestDb;
use std::sync::Arc;

#[tokio::test]
async fn f179_review_and_undo_of_a_merged_bug_fix_reverts_it_and_asks_again() {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    let fake = Arc::new(Fake::default());
    fake.with(|f| {
        f.issues.push(Issue {
            number: 7,
            title: "The queue skips an entry".into(),
            body: "The second entry is never merged.".into(),
        });
        f.main_suite = vec![passing("tests.test_queue", "test_order")];
        f.config = Some("test = \"uv run pytest\"\n".into());
        f.reproduce.push_back(StepScript::ok(vec![commit(
            "Reproduce #7: The queue skips an entry",
            &[(
                "tests/test_queue.py",
                &["def test_second():", "    assert False"],
            )],
        )]));
        f.fix.push_back(StepScript::ok(vec![commit(
            "Fix #7: The queue skips an entry",
            &[("crates/b42-queue/src/engine.rs", &["// take every entry"])],
        )]));
        f.ci_for_pushes
            .push_back(ci_red(vec![failed_test("tests.test_queue", "test_second")]));
        f.ci_for_pushes.extend(std::iter::repeat_n(ci_green(), 4));
        f.queue_outcomes
            .extend(
                [QueueState::Merged, QueueState::Checking].map(|state| QueueEntryState {
                    state,
                    detail: String::new(),
                }),
            );
    });
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    )
    .with_undo(fake.clone());
    for _ in 0..3 {
        run_lane(&db.pool, &lane, repo).await.unwrap();
    }
    let bug = store::list(&db.pool).await.unwrap().remove(0);
    assert_eq!(bug.state, "done");
    let judged = bug.green_sha.clone().unwrap();

    // bureau42 approved the protected-path merge while the owner was away.
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (repo_id, kind, subject, title, options)
         values ($1, 'exception', 'bug #7', 'Protected paths',
                 array['approve','send back','drop'])
         returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, "approve", None)
        .await
        .unwrap();
    drop(conn);
    let row: i64 = sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha, ask_item_id)
         values ($1, 101, 'bug/7', 'merged', 'mergesha', $2) returning id",
    )
    .bind(repo)
    .bind(item)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(Some(row), bug.queue_entry_id);
    let decision: i64 = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, undo,
             critical, head)
         values (1, $1, 'protected-path', $2, 'Protected paths', 'approve', 'Tests cover it',
             'Revert the merge', true, $3)
         returning number",
    )
    .bind(item)
    .bind(format!("bug {}", bug.id))
    .bind(&judged)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    review::undo(&db.pool, decision).await.unwrap();

    run_lane(&db.pool, &lane, repo).await.unwrap();

    assert_eq!(
        fake.reverts(),
        [(decision, vec![(101, "mergesha".to_owned())])]
    );
    let branch = format!("undo/{decision}");
    let revert: Vec<String> =
        sqlx::query_scalar("select state from queue_entries where branch = $1")
            .bind(&branch)
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(revert, ["queued"]);
    assert!(fake.reapplied().is_empty(), "the revert has not merged yet");

    // The queue merged the revert, after the owner's approval.
    sqlx::query(
        "update queue_entries set state = 'merged', merged_sha = 'revertsha' where branch = $1",
    )
    .bind(&branch)
    .execute(&db.pool)
    .await
    .unwrap();
    for _ in 0..2 {
        run_lane(&db.pool, &lane, repo).await.unwrap();
    }

    let bug = store::get(&db.pool, bug.id).await.unwrap().unwrap();
    assert_eq!(bug.state, "queued");
    let (pr, fresh) = fake.with(|f| f.enqueued.last().unwrap().clone());
    assert_ne!(pr, 101, "a new pull request asks the owner again");
    assert_eq!(fake.reapplied(), [(fresh, judged)]);
    assert_eq!(fake.with(|f| f.runs.len()), 2, "no step runs for the undo");
    db.drop().await;
}
