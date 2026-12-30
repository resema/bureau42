//! Bug #205: the merge queue ends a bug's pull request with "conflict with
//! main", and the lane queues the same branch again without bringing it up to
//! `main`, so it can only fail the same way.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::{Lane, Outcome, Ports, store};
use common::TestDb;
use std::sync::Arc;

fn fix(line: &str) -> StepScript {
    StepScript::ok(vec![commit(
        "Fix #7: wrong total",
        &[("src/model.py", &[line])],
    )])
}

#[tokio::test]
async fn bug205_a_branch_in_conflict_with_main_is_not_queued_again_without_main() {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "wrong total".into(),
            body: "The total is wrong.".into(),
        });
        s.config = Some("test = \"uv run pytest\"\n".into());
        s.reproduce.push_back(StepScript::ok(vec![commit(
            "Reproduce #7: wrong total",
            &[("tests/test_model.py", &["def test_total():"])],
        )]));
        s.fix.push_back(fix("return total"));
        // What a rerun of the Fix step on the bug branch gives: one more
        // commit, and nothing of `main` in it.
        s.fix.push_back(fix("return abs(total)"));
        s.ci_for_pushes
            .push_back(ci_red(vec![failed_test("tests.test_model", "test_total")]));
        s.ci_for_pushes.push_back(ci_green());
        s.ci_for_pushes.push_back(ci_green());
        s.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "conflict with main".into(),
        });
    });
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );
    lane.intake(repo_id).await.unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;

    // Up to the first entry in the queue.
    let mut runs_before = 0;
    for _ in 0..20 {
        lane.tick(id).await.unwrap();
        if fake.with(|f| !f.enqueued.is_empty()) {
            runs_before = fake.with(|f| f.runs.len());
            break;
        }
    }
    assert_eq!(fake.with(|f| f.enqueued.len()), 1, "the fix was queued");

    // Past the conflict, until the lane rests. An error is a rest too: the
    // fake has no script for a step this test does not know.
    for _ in 0..20 {
        if !matches!(lane.tick(id).await, Ok(Outcome::Advanced)) {
            break;
        }
    }

    fake.with(|f| {
        // A step that brings `main` in either merges it into the branch or
        // starts from it.
        let brought_main = f.runs[runs_before..]
            .iter()
            .any(|r| r.base_branch == "main" || r.merge_branch.as_deref() == Some("main"));
        assert!(
            f.enqueued.len() == 1 || brought_main,
            "queued again after \"conflict with main\" without a step that has `main`: \
             runs after the conflict (step, base, merge) = {:?}",
            f.runs[runs_before..]
                .iter()
                .map(|r| (r.step.as_str(), &r.base_branch, &r.merge_branch))
                .collect::<Vec<_>>()
        );
    });
    db.drop().await;
}
