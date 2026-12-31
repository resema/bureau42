//! Bug #366: a test change the owner approved is made by no step. Fix may not
//! change tests, so the run after the answer has to be one that may: Reproduce.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store;
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const QUESTION: &str = "Change `tests/test_model.py` line 2 from `assert False` to \
                        `assert total() == 0`?";
const YES: &str = "Yes, change that line.";

#[tokio::test]
async fn an_approved_test_change_goes_to_reproduce_not_to_fix() {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let test_commit = || {
        StepScript::ok(vec![commit(
            "Reproduce #7: Zero discount gives -0.00",
            &[(
                "tests/test_model.py",
                &["def test_zero_discount():", "    assert False"],
            )],
        )])
    };
    let fix_commit = || {
        StepScript::ok(vec![commit(
            "Fix #7: Zero discount gives -0.00",
            &[("src/invoice/model.py", &["    return abs(total)"])],
        )])
    };
    let red = || ci_red(vec![failed_test("tests.test_model", "test_zero_discount")]);
    let asks = format!(
        "## State\nCI stays red.\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n\
         ## Next\n- QUESTION: {QUESTION}\n"
    );
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "Zero discount gives -0.00".into(),
            body: "A discount equal to the subtotal prints -0.00.".into(),
        });
        s.main_suite = vec![passing("tests.test_other", "test_c")];
        s.config = Some("test = \"uv run pytest\"\n".into());
        s.reproduce.extend([test_commit(), test_commit()]);
        s.fix
            .extend([fix_commit().with_handoff(&asks), fix_commit()]);
        // The reproduce commit is red as it should be; the fix stays red.
        s.ci_for_pushes.extend([red(), red()]);
    });
    let (repo,): (i64,) = sqlx::query_as(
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
    lane.intake(repo).await.unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;

    // Until the open question holds the bug.
    let mut outcome = Outcome::Advanced;
    for _ in 0..20 {
        outcome = lane.tick(id).await.unwrap();
        if outcome != Outcome::Advanced {
            break;
        }
    }
    assert_eq!(outcome, Outcome::Waiting);
    assert_eq!(fake.with(|f| f.runs.len()), 2, "Reproduce and Fix ran");

    let item: i64 = sqlx::query_scalar("select inbox_item_id from questions")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    b42_inbox::store::answer(&db.pool, item, "answer", Some(YES))
        .await
        .unwrap();
    for _ in 0..5 {
        if fake.with(|f| f.runs.len()) > 2 {
            break;
        }
        lane.tick(id).await.unwrap();
    }

    fake.with(|f| {
        let next = f.runs.get(2).expect("a run after the answer");
        assert_eq!(
            next.step,
            Step::Reproduce,
            "the step after an approved test change must be one that may change tests"
        );
        assert!(
            next.context_pack.iter().any(|(_, t)| t.contains(YES)),
            "{:?}",
            next.context_pack
        );
    });
    db.drop().await;
}
