//! Bug #246: a bug whose issue somebody else closed stays open in the bug
//! lane, which goes on to run its next step.
//!
//! The issue forge is the real GitHub adapter over a scripted `gh`, so the
//! tests can say how the issue was closed; the other ports are fakes.

mod common;

use b42_bug::fakes::*;
use b42_bug::{Lane, Outcome, Ports, store};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use std::sync::Arc;

const OPEN: &str = r#"{"number": 7, "node_id": "I_7", "title": "wrong total", "body": "The total is wrong.", "state": "open",
 "user": {"login": "o"}, "author_association": "OWNER"}"#;

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    gh: FakeGh,
    repo: i64,
    id: i64,
}

impl World {
    /// Issue 7 is open and taken in as a `recorded` bug.
    async fn new(name: &str) -> World {
        let db = TestDb::migrated().await;
        // The answers are the files r0 (the open bugs) and r1 (issue 7).
        let (bin, gh) = FakeGh::new(name)
            .route(
                "GET repos/o/r/issues?labels=bug&state=open&per_page=100",
                &format!("[{OPEN}]"),
            )
            .route("GET repos/o/r/issues/7", OPEN)
            .route(
                "POST graphql",
                r#"{"data": {"node": {
                "userContentEdits": {"pageInfo": {"hasNextPage": false}, "nodes": []},
                "timelineItems": {"nodes": []},
                "renames": {"pageInfo": {"hasPreviousPage": false}, "nodes": []}}}}"#,
            )
            .build_by_number(&[(
                7,
                issue_answer("wrong total", "The total is wrong.", Some("o"), &[]),
            )]);
        let fake = Arc::new(Fake::default());
        fake.with(|s| {
            s.config = Some("test = \"uv run pytest\"\n".into());
            s.reproduce.push_back(StepScript::ok(vec![commit(
                "Reproduce #7: wrong total",
                &[("tests/test_model.py", &["def test_total():"])],
            )]));
            s.fix.push_back(StepScript::ok(vec![commit(
                "Fix #7: wrong total",
                &[("src/model.py", &["return total"])],
            )]));
            s.ci_for_pushes
                .push_back(ci_red(vec![failed_test("tests.test_model", "test_total")]));
        });
        let repo = db.repo("demo", "o/r").await;
        let lane = Lane::new(
            db.pool.clone(),
            Ports {
                forge: Arc::new(GitHub::new(
                    Gh::with_bin(bin.display().to_string()),
                    "https://github.com",
                )),
                code: fake.clone(),
                runner: fake.clone(),
                queue: fake.clone(),
                inbox: fake.clone(),
            },
        );
        assert_eq!(lane.intake(repo).await.unwrap(), 1);
        let id = store::list(&db.pool).await.unwrap()[0].id;
        World {
            db,
            fake,
            lane,
            gh,
            repo,
            id,
        }
    }

    /// Somebody else closes issue 7 with GitHub's `state_reason`.
    fn close_issue(&self, reason: &str) {
        std::fs::write(self.gh.dir.join("r0"), "[]").unwrap();
        let closed = OPEN.replace(
            r#""state": "open""#,
            &format!(r#""state": "closed", "state_reason": "{reason}""#),
        );
        std::fs::write(self.gh.dir.join("r1"), closed).unwrap();
    }

    /// The next pass over the bug: intake, then one tick.
    async fn pass(&self) -> Outcome {
        self.lane.intake(self.repo).await.unwrap();
        self.lane.tick(self.id).await.unwrap()
    }

    async fn bug(&self) -> store::Bug {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    fn runs(&self) -> Vec<&'static str> {
        self.fake
            .with(|f| f.runs.iter().map(|r| r.step.as_str()).collect())
    }
}

#[tokio::test]
async fn bug246_a_red_bug_whose_issue_was_completed_is_done_without_a_fix_run() {
    let w = World::new("bug246-completed").await;
    w.pass().await;
    w.pass().await;
    assert_eq!(w.bug().await.state, "red");

    w.close_issue("completed");
    let outcome = w.pass().await;

    assert_eq!(w.runs(), ["reproduce"], "no step after the issue closed");
    let bug = w.bug().await;
    assert_eq!(bug.state, "done");
    assert_eq!(outcome, Outcome::Stopped);
    assert!(
        bug.detail.contains("completed"),
        "the bug does not say why: {:?}",
        bug.detail
    );
    w.db.drop().await;
}

#[tokio::test]
async fn bug246_a_recorded_bug_whose_issue_was_not_planned_is_dropped_without_a_run() {
    let w = World::new("bug246-not-planned").await;

    w.close_issue("not_planned");
    let outcome = w.pass().await;

    assert!(w.runs().is_empty(), "steps ran: {:?}", w.runs());
    assert_eq!(outcome, Outcome::Stopped);
    let bug = w.bug().await;
    // Today a dropped bug is an `exception` that nothing moves on.
    assert!(
        ["exception", "dropped"].contains(&bug.state.as_str()),
        "state {:?}",
        bug.state
    );
    let shown = store::render(&bug);
    assert!(
        shown.contains("not planned") || shown.contains("not_planned"),
        "the bug does not say why: {shown}"
    );
    w.db.drop().await;
}
