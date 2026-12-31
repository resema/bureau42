//! Bug #366: a test change the owner approved is made by no step. Build may not
//! change tests, so the run after the answer has to be one that may: Test.

mod common;

use b42_bug::fakes::{Fake, StepScript, ci_red, commit, failed_test, passing};
use b42_bug::ports::Step;
use b42_feature::Outcome;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane};
use common::TestDb;
use std::sync::Arc;

const QUESTION: &str = "Change `tests/test_writer.py` line 2 from `assert False` to \
                        `assert export() == 2`?";
const YES: &str = "Yes, change that line.";

#[tokio::test]
async fn an_approved_test_change_goes_to_test_not_to_build() {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo, 3, "Export", "body")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    let story = Story {
        n: None,
        builds: vec![],
        id: "writer".into(),
        title: "Story writer".into(),
        after: vec![],
        paths: vec!["src/writer/**".into(), "tests/test_writer.py".into()],
        spec: "Do writer.".into(),
        changes_tests: vec![],
    };
    load_stories(&db.pool, feature, &[story]).await.unwrap();
    sqlx::query("update stories set state = 'ready'")
        .execute(&db.pool)
        .await
        .unwrap();

    let test_commit = || {
        StepScript::ok(vec![commit(
            "Test 3/writer",
            &[(
                "tests/test_writer.py",
                &["def test_writer():", "    assert False"],
            )],
        )])
    };
    let build_commit = || {
        StepScript::ok(vec![commit(
            "Build 3/writer",
            &[("src/writer/code.py", &["x = 1"])],
        )])
    };
    let red = || ci_red(vec![failed_test("tests.test_writer", "test_writer")]);
    let asks = format!(
        "# Handoff\n\n## State\nCI stays red.\n\n## Assumptions\nnone\n\n\
         ## Owner answers\nnone\n\n## Next\n- QUESTION: {QUESTION}\n"
    );
    fake.with(|s| {
        s.main_suite = vec![passing("tests.test_old", "test_was_green")];
        s.test.extend([test_commit(), test_commit()]);
        s.build
            .extend([build_commit().with_handoff(&asks), build_commit()]);
        // The test commit is red as it should be; the build stays red.
        s.ci_for_pushes.extend([red(), red()]);
    });
    let lane = StoryLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: design.clone(),
            host: design.clone(),
        },
    );

    // Until the open question holds the story.
    let mut outcome = Outcome::Advanced;
    for _ in 0..20 {
        outcome = lane.tick(feature, "writer").await.unwrap();
        if outcome != Outcome::Advanced {
            break;
        }
    }
    assert_eq!(outcome, Outcome::Waiting);
    assert_eq!(fake.with(|f| f.runs.len()), 2, "Test and Build ran");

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
        lane.tick(feature, "writer").await.unwrap();
    }

    fake.with(|f| {
        let next = f.runs.get(2).expect("a run after the answer");
        assert_eq!(
            next.step,
            Step::Test,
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
