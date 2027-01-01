//! Bug #384: a yes of bureau42 to a test change question of Build approves
//! the test change like one of the owner. Only the owner's answer may do that.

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

const QUESTION: &str = "TEST CHANGE: tests/test_writer.py:2: expect `assert export() == 2`";

#[tokio::test]
async fn a_test_change_that_only_bureau42_approved_does_not_go_to_test() {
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
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, "answer", Some("Yes, change it."))
        .await
        .unwrap();
    drop(conn);
    for _ in 0..5 {
        if fake.with(|f| f.runs.len()) > 2 {
            break;
        }
        lane.tick(feature, "writer").await.unwrap();
    }

    fake.with(|f| {
        assert!(
            f.runs.iter().skip(2).all(|r| r.step != Step::Test),
            "bureau42's yes must not start a run that may change tests"
        );
    });
    db.drop().await;
}
