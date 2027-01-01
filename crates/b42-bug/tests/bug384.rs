//! Bug #384: a yes of bureau42 to a test change question of Fix approves the
//! test change like one of the owner. Only the owner's answer may do that.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store;
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const QUESTION: &str = "TEST CHANGE: tests/test_model.py:2: expect `assert total() == 0`";

#[tokio::test]
async fn a_test_change_that_only_bureau42_approved_does_not_go_to_reproduce() {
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
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, "answer", Some("Yes, change it."))
        .await
        .unwrap();
    drop(conn);
    for _ in 0..5 {
        if fake.with(|f| f.runs.len()) > 2 {
            break;
        }
        lane.tick(id).await.unwrap();
    }

    fake.with(|f| {
        assert!(
            f.runs.iter().skip(2).all(|r| r.step != Step::Reproduce),
            "bureau42's yes must not start a run that may change tests"
        );
    });
    db.drop().await;
}
