//! Bug #224: the Inbox item for red CI quotes the end of the log, not the error.
//! A stored log goes through the GitHub adapter into a lane, and the Inbox body
//! it raises is read.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::{Lane, Outcome, Ports, store};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use std::sync::Arc;

const CHECKS_RED: &str = r#"{"total_count": 1, "check_runs": [
 {"name": "rust", "status": "completed", "conclusion": "failure", "html_url": "https://github.com/o/r/runs/1"}]}"#;

const RUNS: &str = r#"{"workflow_runs": [
 {"id": 555, "conclusion": "failure", "html_url": "https://github.com/o/r/actions/runs/555"}]}"#;

/// What still prints after the error: more lines than the log tail holds.
fn later_output() -> String {
    let step = "rust\tRun cargo nextest\t2026-12-28T09:01:00.0000000Z";
    let doc_tests = format!(
        "{step}    Doc-tests b42_store\n\
         {step} running 0 tests\n\
         {step} test result: ok. 0 passed; 0 failed; 0 ignored\n"
    );
    format!(
        "{}{step} ##[error]Process completed with exit code 101.\n",
        doc_tests.repeat(100)
    )
}

/// The CI status the GitHub adapter reads from a red run with this log.
async fn red_ci(name: &str, stored: &str) -> CiStatus {
    let log = stored.replace("<ESC>", "\x1b") + &later_output();
    let (bin, _gh) = FakeGh::new(name)
        .route(
            "GET repos/o/r/commits/ccc/check-runs?per_page=100",
            CHECKS_RED,
        )
        .route("GET repos/o/r/actions/runs?head_sha=ccc&per_page=20", RUNS)
        .route("run view 555", &log)
        .build();
    let repo = RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    };
    GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    )
    .ci_status(&repo, "ccc")
    .await
    .unwrap()
}

fn step(message: &str, file: &str) -> StepScript {
    StepScript::ok(vec![commit(message, &[(file, &["x"])])])
}

/// The body of the Inbox item a bug raises when CI stays red with `red`.
async fn inbox_body(red: CiStatus) -> String {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "Red".into(),
            body: "It is red.".into(),
        });
        s.main_suite = vec![passing("tests.test_other", "test_c")];
        s.config = Some("test = \"uv run pytest\"\n".into());
        s.reproduce
            .push_back(step("Reproduce #7: Red", "tests/test_model.py"));
        s.ci_for_pushes
            .push_back(ci_red(vec![failed_test("tests.test_model", "test_red")]));
        // The fix and its one automatic rerun both end red.
        for _ in 0..2 {
            s.fix.push_back(step("Fix #7: Red", "src/model.py"));
            s.ci_for_pushes.push_back(red.clone());
        }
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
    );
    lane.intake(repo_id).await.unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    for _ in 0..60 {
        if lane.tick(id).await.unwrap() != Outcome::Advanced {
            break;
        }
    }
    let body = fake.with(|s| {
        assert_eq!(s.inbox.len(), 1, "one Inbox item");
        s.inbox[0].2.clone()
    });
    db.drop().await;
    body
}

async fn assert_quotes_the_error(name: &str, stored: &str, wanted: &[&str]) {
    let body = inbox_body(red_ci(name, stored).await).await;
    assert!(body.contains("CI is red after the fix"), "{body}");
    for want in wanted {
        assert!(body.contains(want), "missing {want:?} in:\n{body}");
    }
    // A few lines of context may show some later output, the log tail shows all of it.
    assert!(
        body.matches("Doc-tests b42_store").count() <= 5,
        "the body quotes the tail:\n{body}"
    );
}

#[tokio::test]
async fn bug224_a_failed_compile_is_quoted_not_the_log_tail() {
    assert_quotes_the_error(
        "bug224-compile",
        include_str!("fixtures/bug224-compile.log"),
        &[
            "error[E0050]",
            "method `push_branch` has 5 parameters",
            "crates/b42-wire/src/github.rs:120:26",
            "error[E0061]",
            "this method takes 5 arguments but 4 arguments were supplied",
        ],
    )
    .await;
}

#[tokio::test]
async fn bug224_a_failed_test_is_quoted_not_the_log_tail() {
    assert_quotes_the_error(
        "bug224-test",
        include_str!("fixtures/bug224-test.log"),
        &[
            "b42-store::usage a_reading_expires",
            "panicked at crates/b42-store/tests/usage.rs:40:5",
            "assertion `left == right` failed",
        ],
    )
    .await;
}

#[tokio::test]
async fn bug224_a_failed_lint_is_quoted_not_the_log_tail() {
    assert_quotes_the_error(
        "bug224-lint",
        include_str!("fixtures/bug224-lint.log"),
        &[
            "this `if` statement can be collapsed",
            "crates/b42-store/src/usage.rs:41:5",
        ],
    )
    .await;
}
