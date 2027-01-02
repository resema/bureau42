mod common;

use b42_auto::classify::{Case, Class, Classified, Thing, classify};
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store::{self, Bug};
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ISSUE: i32 = 7;
const TEST_FILE: &str = "tests/test_model.py";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    repo_id: i64,
    /// Time the lane's clock has run ahead of its start.
    elapsed: Arc<Mutex<Duration>>,
}

async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: ISSUE,
            title: "Zero discount gives -0.00".into(),
            body: "A discount equal to the subtotal prints -0.00.".into(),
        });
        s.main_suite = vec![
            passing("tests.test_model", "test_round_money_half_up"),
            passing("tests.test_render", "test_render_empty"),
            passing("tests.test_other", "test_c"),
        ];
        s.config =
            Some("test = \"uv run pytest\"\nnever = [\".github/**\", \"bureau42.toml\"]\n".into());
    });
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let elapsed = Arc::new(Mutex::new(Duration::ZERO));
    let (start, e) = (Instant::now(), elapsed.clone());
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
    .with_clock(Arc::new(move || start + *e.lock().unwrap()));
    World {
        db,
        fake,
        lane,
        repo_id,
        elapsed,
    }
}

impl World {
    /// Move the lane's clock forward.
    fn advance(&self, by: Duration) {
        *self.elapsed.lock().unwrap() += by;
    }

    /// Intake, and the id of the one bug.
    async fn bug_id(&self) -> i64 {
        self.lane.intake(self.repo_id).await.unwrap();
        store::list(&self.db.pool).await.unwrap()[0].id
    }

    /// Tick until the bug waits or stops.
    async fn drive(&self, id: i64) -> Outcome {
        for _ in 0..60 {
            let o = self.lane.tick(id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("bug does not come to rest");
    }

    async fn bug(&self, id: i64) -> Bug {
        store::get(&self.db.pool, id).await.unwrap().unwrap()
    }

    fn script_repro(&self, s: StepScript) {
        self.fake.with(|f| f.reproduce.push_back(s));
    }
    fn script_fix(&self, s: StepScript) {
        self.fake.with(|f| f.fix.push_back(s));
    }
    fn script_ci(&self, c: CiStatus) {
        self.fake.with(|f| f.ci_for_pushes.push_back(c));
    }
}

fn repro() -> StepScript {
    StepScript::ok(vec![commit(
        "Reproduce #7: Zero discount gives -0.00",
        &[(
            TEST_FILE,
            &["def test_zero_discount():", "    assert False"],
        )],
    )])
}

fn fix() -> StepScript {
    StepScript::ok(vec![commit(
        "Fix #7: Zero discount gives -0.00",
        &[("src/invoice/model.py", &["    return abs(total)"])],
    )])
}

fn red_on_new_test() -> CiStatus {
    ci_red(vec![failed_test("tests.test_model", "test_zero_discount")])
}

// ---- SYS-1

#[tokio::test]
async fn sys1_intake_records_open_bug_issues_once() {
    let w = world().await;
    assert_eq!(w.lane.intake(w.repo_id).await.unwrap(), 1);
    assert_eq!(w.lane.intake(w.repo_id).await.unwrap(), 0);
    let bugs = store::list(&w.db.pool).await.unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].state, "recorded");
    assert_eq!(bugs[0].issue_number, ISSUE);
    w.db.drop().await;
}

#[tokio::test]
async fn sys1_intake_without_new_issues_uses_no_bug_id() {
    let w = world().await;
    let first = w.bug_id().await;
    for _ in 0..3 {
        assert_eq!(w.lane.intake(w.repo_id).await.unwrap(), 0);
    }
    w.fake.with(|s| {
        s.issues.push(Issue {
            number: ISSUE + 1,
            title: "Second".into(),
            body: String::new(),
        })
    });
    assert_eq!(w.lane.intake(w.repo_id).await.unwrap(), 1);
    let ids: Vec<i64> = store::list(&w.db.pool)
        .await
        .unwrap()
        .iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, vec![first, first + 1]);
    w.db.drop().await;
}

#[tokio::test]
async fn sys1_intake_leaves_a_later_state_alone() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.lane.tick(id).await.unwrap();
    w.lane.intake(w.repo_id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "reproducing");
    w.db.drop().await;
}

// ---- happy path (SYS-2 to SYS-7)

#[tokio::test]
async fn sys7_a_bug_goes_from_issue_to_done_and_the_issue_is_closed_with_the_merge_link() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());

    assert_eq!(w.drive(id).await, Outcome::Stopped);

    let b = w.bug(id).await;
    assert_eq!(b.state, "done");
    assert_eq!(b.branch.as_deref(), Some("bug/7"));
    assert_eq!(b.merge_sha.as_deref(), Some("mergesha"));
    assert_eq!(b.failing_tests, ["tests/test_model.py::test_zero_discount"]);
    w.fake.with(|f| {
        // Reproduce pushed with force (it may replace an earlier attempt), fix did not.
        assert_eq!(f.pushes.len(), 2);
        assert!(f.pushes[0].2 && !f.pushes[1].2);
        assert!(f.pushes.iter().all(|p| p.0 == "bug/7"));
        assert_eq!(f.prs.len(), 1);
        let (title, body) = &f.prs[0];
        assert_eq!(title, "Fix #7: Zero discount gives -0.00");
        assert!(body.contains("#7"));
        assert!(body.contains(&f.pushes[0].1) && body.contains(&f.pushes[1].1));
        assert!(body.contains("https://ci/red") && body.contains("https://ci/green"));
        assert_eq!(f.enqueued, [(101, "bug/7".to_string())]);
        assert_eq!(f.closed.len(), 1);
        assert_eq!(f.closed[0].0, ISSUE);
        // The note says what the fix changed, with no link (SYS-30).
        let note = &f.closed[0].1;
        assert!(
            note.contains("mergesh") && note.contains("pull request #101"),
            "{note}"
        );
        assert!(note.contains("Files changed:"), "{note}");
        b42_inbox::assert_self_contained(note);
        assert!(f.inbox.is_empty());
        // The fix runs on the bug branch.
        assert_eq!(f.runs[0].base_branch, "main");
        assert_eq!(f.runs[1].base_branch, "bug/7");
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys7_issue_stays_open_while_ci_on_main_is_pending_and_red_main_is_an_exception() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| f.main_ci = CiStatus::Pending);
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "queued");
    assert!(w.fake.with(|f| f.closed.is_empty()));

    w.fake
        .with(|f| f.main_ci = ci_red(vec![failed_test("tests.x", "test_y")]));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "exception");
    assert!(w.fake.with(|f| f.closed.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys3_pending_ci_makes_the_lane_wait_without_running_anything() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "reproducing");
    assert_eq!(w.fake.with(|f| f.runs.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_red_main_after_the_merge_offers_only_drop() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake
        .with(|f| f.main_ci = ci_red(vec![failed_test("tests.x", "test_y")]));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "exception");
    w.fake.with(|f| {
        let (_, title, body, options) = f.inbox.last().unwrap();
        assert!(title.contains("CI red on main"));
        assert_eq!(options, &["drop"]);
        assert!(!body.contains("retry"), "{body}");
    });
    // dropping it ends the bug
    w.fake.with(|f| f.answers.insert(1, "drop".into()));
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(
        w.bug(id).await.detail,
        "dropped: fix merged; dropped after a red main"
    );
    w.db.drop().await;
}

// ---- red proof (SYS-2, SYS-3)

/// Run the lane with two bad reproduce results: one automatic retry with the
/// reason as new input, then an exception.
async fn red_rejected_twice(bad: impl Fn() -> StepScript, ci: Vec<CiStatus>, reason: &str) {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(bad());
    w.script_repro(bad());
    for c in ci {
        w.script_ci(c);
    }
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception", "{b:?}");
    assert_eq!(b.resume_state.as_deref(), Some("recorded"));
    assert!(b.detail.contains(reason), "{}", b.detail);
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 2, "exactly one retry");
        assert!(!f.runs[0].prompt.contains("previous attempt"));
        assert!(f.runs[1].prompt.contains("previous attempt"));
        assert!(f.runs[1].prompt.contains(reason), "{}", f.runs[1].prompt);
        assert_eq!(f.inbox.len(), 1);
        assert!(f.prs.is_empty());
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys2_red_proof_rejects_two_commits() {
    red_rejected_twice(
        || {
            StepScript::ok(vec![
                commit("a", &[(TEST_FILE, &["def test_a():"])]),
                commit("b", &[(TEST_FILE, &["def test_b():"])]),
            ])
        },
        vec![],
        "exactly one commit",
    )
    .await;
}

#[tokio::test]
async fn sys2_red_proof_rejects_a_non_test_file() {
    red_rejected_twice(
        || {
            StepScript::ok(vec![commit(
                "a",
                &[
                    (TEST_FILE, &["def test_a():"]),
                    ("src/invoice/model.py", &["x = 1"]),
                ],
            )])
        },
        vec![],
        "src/invoice/model.py",
    )
    .await;
}

#[tokio::test]
async fn sys2_red_proof_rejects_a_commit_that_adds_no_test() {
    let w = marked_world(CiStatus::Pending, None).await;
    w.fake.with(|s| {
        let red = vec![failed_test(
            "tests.acceptance.3.test_export",
            "test_two_lines",
        )];
        s.main_ci_at.insert("base0".into(), ci_red(red));
    });
    let id = w.bug_id().await;
    w.script_repro(StepScript::ok(vec![commit(
        "a",
        &[(TEST_FILE, &["x = 1"])],
    )]));
    w.script_ci(ci_red(vec![failed_test(
        "tests.acceptance.3.test_export",
        "test_two_lines",
    )]));
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    let b = w.bug(id).await;
    assert_eq!((b.state.as_str(), b.retries), ("recorded", 1));
    assert!(b.input.unwrap().contains("adds no test"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys3_the_base_report_is_waited_for_and_without_one_the_bug_stops() {
    let w = world().await;
    w.fake.with(|s| {
        s.reports.insert("base0".into(), Report::Pending);
    });
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    w.fake.with(|s| {
        s.reports
            .insert("base0".into(), Report::Missing("expired".into()));
    });
    w.lane.tick(id).await.unwrap();
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert!(
        b.detail.contains("no test report of the base commit base0")
            && b.detail.contains("expired"),
        "{}",
        b.detail
    );
    w.fake
        .with(|f| assert_eq!(f.runs.len(), 1, "no run is spent"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys3_red_proof_rejects_ci_green_on_the_reproduce_commit() {
    red_rejected_twice(repro, vec![ci_green(), ci_green()], "do not fail").await;
}

#[tokio::test]
async fn sys3_red_proof_rejects_failure_in_old_test() {
    let old = || {
        ci_red(vec![failed_test(
            "tests.test_model",
            "test_round_money_half_up",
        )])
    };
    red_rejected_twice(repro, vec![old(), old()], "test_round_money_half_up").await;
}

#[tokio::test]
async fn sys3_red_proof_rejects_a_failure_that_mixes_new_and_old_tests() {
    let mixed = || {
        ci_red(vec![
            failed_test("tests.test_model", "test_zero_discount"),
            failed_test("tests.test_render", "test_render_empty"),
        ])
    };
    red_rejected_twice(repro, vec![mixed(), mixed()], "test_render_empty").await;
}

#[tokio::test]
async fn sys3_red_proof_accepts_a_parametrized_failure_of_an_added_test() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(ci_red(vec![failed_test(
        "tests.test_model",
        "test_zero_discount[0.19]",
    )]));
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    let b = w.bug(id).await;
    assert_eq!(b.state, "red");
    assert_eq!(
        b.failing_tests,
        ["tests/test_model.py::test_zero_discount[0.19]"]
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys2_a_rejected_reproduce_is_retried_once_with_the_reason_and_can_then_succeed() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::ok(vec![commit("a", &[("src/x.py", &["x"])])]));
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake
        .with(|f| assert!(f.runs[1].prompt.contains("src/x.py")));
    w.db.drop().await;
}

// ---- green proof (SYS-4, SYS-5)

#[tokio::test]
async fn sys4_green_proof_rejects_a_fix_touching_a_test_file() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    let bad = || StepScript::ok(vec![commit("f", &[(TEST_FILE, &["    assert True"])])]);
    w.script_fix(bad());
    w.script_fix(bad());
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert_eq!(b.resume_state.as_deref(), Some("red"));
    assert!(b.detail.contains("must not change test files"));
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3, "one reproduce, fix and one retry");
        assert_eq!(f.pushes.len(), 1, "a rejected fix is never pushed");
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys4_green_proof_rejects_a_fix_touching_a_file_the_reproduce_commit_touched() {
    let w = world().await;
    let id = w.bug_id().await;
    // Test paths configured so that only tests/test_model.py is a test path
    // would hide this rule; use a repro file outside the default test glob.
    w.fake
        .with(|f| f.config = Some("tests = [\"tests/**\", \"conftest.py\"]\n".into()));
    w.script_repro(StepScript::ok(vec![commit(
        "r",
        &[
            ("conftest.py", &["# x"]),
            (TEST_FILE, &["def test_zero_discount():"]),
        ],
    )]));
    w.script_ci(red_on_new_test());
    // A fix may not touch conftest.py (the repro touched it) even though the
    // config of the fix run is the same.
    let bad = || StepScript::ok(vec![commit("f", &[("conftest.py", &["# y"])])]);
    w.script_fix(bad());
    w.script_fix(bad());
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert!(b.detail.contains("conftest.py"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_green_proof_rejects_a_fix_touching_a_never_path_without_a_retry() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.script_fix(StepScript::ok(vec![commit(
        "f",
        &[(".github/workflows/ci.yml", &["run: true"])],
    )]));
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert!(b.detail.contains(".github/workflows/ci.yml"));
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 2);
        assert_eq!(f.pushes.len(), 1);
        assert!(f.inbox[0].1.contains("never"));
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys5_ci_red_after_the_fix_retries_the_fix_once_with_the_failure_output() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_red(vec![failed_test(
        "tests.test_model",
        "test_zero_discount",
    )]));
    w.script_ci(ci_green());
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3);
        assert!(f.runs[2].prompt.contains("assert 1 == 2"));
        assert!(
            f.runs[2]
                .context_pack
                .iter()
                .any(|(n, c)| n == "ci-output.txt" && c.contains("assert 1 == 2"))
        );
        // The retry adds to the branch: no force.
        assert!(!f.pushes[2].2);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_ci_red_after_one_retry_raises_an_exception() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_red(vec![failed_test(
        "tests.test_model",
        "test_zero_discount",
    )]));
    w.script_ci(ci_red(vec![failed_test(
        "tests.test_model",
        "test_zero_discount",
    )]));
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert_eq!(b.retries, 1);
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3, "reproduce, fix, one fix retry");
        assert!(f.prs.is_empty());
    });
    w.db.drop().await;
}

// ---- queue failure (SYS-6)

#[tokio::test]
async fn sys6_a_pull_request_still_in_the_queue_makes_the_lane_wait() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| {
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Checking,
            detail: String::new(),
        })
    });
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "queued");
    w.db.drop().await;
}

fn queue_failed(detail: &str) -> QueueEntryState {
    QueueEntryState {
        state: QueueState::Failed,
        detail: detail.into(),
    }
}

#[tokio::test]
async fn sys6_queue_failure_returns_to_fix_once_with_the_queue_detail_and_the_same_pr() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.script_ci(ci_green());
    w.fake.with(|f| {
        f.queue_outcomes
            .push_back(queue_failed("CI failed after update: test_x"))
    });
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3);
        assert!(f.runs[2].prompt.contains("CI failed after update: test_x"));
        assert_eq!(f.prs.len(), 1, "no second pull request");
        assert_eq!(f.enqueued.len(), 2);
        assert_eq!(f.closed.len(), 1);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys6_a_second_queue_failure_raises_an_exception() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.script_ci(ci_green());
    w.fake.with(|f| {
        f.queue_outcomes.push_back(queue_failed("first"));
        f.queue_outcomes.push_back(queue_failed("second"));
    });
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert!(b.detail.contains("second"));
    assert_eq!(w.fake.with(|f| f.runs.len()), 3);
    w.db.drop().await;
}

// ---- exceptions (SYS-8, SYS-9)

#[tokio::test]
async fn sys8_an_exception_raises_an_inbox_item_with_retry_and_drop() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::failed(
        FailReason::Budget,
        "token budget 200000 used up",
    ));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "exception");
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 1, "a budget overrun is not retried");
        let (subject, title, body, options) = &f.inbox[0];
        assert_eq!(subject, "bug #7");
        assert!(title.contains("over budget"));
        assert!(body.contains("token budget 200000 used up"));
        assert!(body.contains("Zero discount gives -0.00"));
        for want in [
            "What happened:",
            "What was tried:",
            "The error text:",
            "retry: run the step again",
            "drop: leave the bug stopped",
        ] {
            assert!(body.contains(want), "missing {want:?} in:\n{body}");
        }
        b42_inbox::assert_self_contained(body);
        assert_eq!(options, &["retry", "drop"]);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys9_same_input_refusal_and_timeout_raise_without_retry() {
    for reason in [FailReason::SameInput, FailReason::Timeout] {
        let w = world().await;
        let id = w.bug_id().await;
        w.script_repro(StepScript::failed(reason, "x"));
        w.drive(id).await;
        assert_eq!(w.bug(id).await.state, "exception");
        assert_eq!(w.fake.with(|f| f.runs.len()), 1);
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys8_an_agent_error_is_retried_once_with_its_text_as_new_input() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::failed(FailReason::AgentError, "container died"));
    w.script_repro(StepScript::failed(
        FailReason::AgentError,
        "container died again",
    ));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "exception");
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 2);
        assert!(f.runs[1].prompt.contains("container died"));
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_without_an_answer_the_exception_waits() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::failed(FailReason::Budget, "b"));
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    assert_eq!(
        w.fake.with(|f| f.inbox.len()),
        1,
        "one item, not one per tick"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_answer_retry_reruns_the_failed_step_with_the_failure_text_as_input() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::failed(
        FailReason::Budget,
        "token budget used up",
    ));
    w.drive(id).await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| f.answers.insert(1, "retry".into()));
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        assert!(f.runs[1].prompt.contains("token budget used up"));
    });
    w.db.drop().await;
}

#[tokio::test]
async fn bug425_an_answered_retry_item_keeps_its_case() {
    let w = world().await;
    let id = w.bug_id().await;
    // The row of the fake inbox's first item, there before the lane raises it.
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options) \
         values ('exception', 'bug #7', 't', 'b', '{retry,drop}') returning id",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(item, 1);
    w.script_repro(StepScript::failed(
        FailReason::Budget,
        "token budget used up",
    ));
    w.drive(id).await;
    let expected = Class::Case(Classified {
        case: Case::Retry,
        thing: Thing::Bug(id),
        options: ["retry", "drop"].map(String::from).to_vec(),
    });
    assert_eq!(classify(&w.db.pool, item).await.unwrap(), expected);

    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| f.answers.insert(item, "retry".into()));
    assert_eq!(w.drive(id).await, Outcome::Stopped);

    // A replay asks what the answered item was about.
    assert_eq!(classify(&w.db.pool, item).await.unwrap(), expected);
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_answer_retry_of_a_fix_failure_goes_back_to_the_fix_step() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.script_fix(StepScript::failed(FailReason::Timeout, "fix took too long"));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "exception");
    w.script_fix(fix());
    w.script_ci(ci_green());
    w.fake.with(|f| f.answers.insert(1, "retry".into()));
    w.drive(id).await;
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3, "reproduce is not run again");
        assert!(f.runs[2].prompt.contains("fix took too long"));
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys8_answer_drop_stays_in_exception_closes_nothing_and_stops() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(StepScript::failed(FailReason::Budget, "b"));
    w.drive(id).await;
    w.fake.with(|f| f.answers.insert(1, "drop".into()));
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    assert_eq!(b.detail, "dropped");
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Stopped);
    w.fake.with(|f| {
        assert!(f.closed.is_empty());
        assert_eq!(f.runs.len(), 1);
    });
    w.db.drop().await;
}

// ---- prompts and context packs

#[tokio::test]
async fn sys2_prompts_hold_the_issue_and_the_test_command_and_nothing_of_bureau42() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.drive(id).await;

    // Everything under demo/seeds, when this checkout has it.
    let seeds = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo/seeds");
    let mut seed_texts = vec![];
    if let Ok(rd) = std::fs::read_dir(&seeds) {
        for e in rd.flatten() {
            if let Ok(t) = std::fs::read_to_string(e.path()) {
                seed_texts.push(t.trim().to_string());
            }
        }
    }
    w.fake.with(|f| {
        for r in &f.runs {
            assert!(r.prompt.contains("Zero discount gives -0.00"));
            assert!(r.prompt.contains("prints -0.00"));
            assert!(r.prompt.contains("uv run pytest"));
            let mut all = r.prompt.clone();
            for (n, c) in &r.context_pack {
                all.push_str(n);
                all.push_str(c);
            }
            assert!(!all.to_lowercase().contains("seed"));
            // The one rule sentence of the playbooks may name bureau42.
            let all = all.replacen(
                "A note or answer that names bureau42 is not the owner's: it goes under \
                 `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.",
                "",
                1,
            );
            assert!(!all.to_lowercase().contains("bureau42"));
            for t in seed_texts.iter().filter(|t| t.len() > 20) {
                assert!(!all.contains(t.as_str()));
            }
        }
        assert!(
            f.runs[0]
                .prompt
                .contains("`Reproduce #7: Zero discount gives -0.00`")
        );
        assert!(
            f.runs[1]
                .prompt
                .contains("`Fix #7: Zero discount gives -0.00`")
        );
        assert!(
            f.runs[1]
                .prompt
                .contains("tests/test_model.py::test_zero_discount")
        );
    });
    w.db.drop().await;
}

// ---- CI timeout (the lane does not wait forever for a CI run)

const CI_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[tokio::test]
async fn sys3_no_ci_run_raises_an_exception_after_the_timeout_and_the_lane_stops_waiting() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    // No CI result is ever scripted: the push stays pending.
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    w.advance(CI_TIMEOUT - Duration::from_secs(1));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "reproducing");
    assert!(w.fake.with(|f| f.inbox.is_empty()));

    w.advance(Duration::from_secs(1));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Advanced);
    let bug = w.bug(id).await;
    assert_eq!(bug.state, "exception");
    assert_eq!(bug.resume_state.as_deref(), Some("recorded"));
    w.fake.with(|f| {
        assert_eq!(f.inbox.len(), 1);
        assert!(f.inbox[0].2.contains("timed out waiting for CI"));
    });
    // An exception waits for the owner; nothing else is raised.
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    assert_eq!(w.fake.with(|f| f.inbox.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys3_a_ci_run_that_appears_before_the_timeout_takes_the_normal_path() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    w.advance(CI_TIMEOUT - Duration::from_secs(1));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);

    let red_sha = w.bug(id).await.red_sha.unwrap();
    w.fake.with(|f| f.ci.insert(red_sha, red_on_new_test()));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "red");
    assert!(w.fake.with(|f| f.inbox.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys5_no_ci_run_on_the_fix_raises_an_exception_that_retries_the_fix() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.script_fix(fix());
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "fixing");
    w.advance(CI_TIMEOUT);
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Advanced);
    let bug = w.bug(id).await;
    assert_eq!(bug.state, "exception");
    assert_eq!(bug.resume_state.as_deref(), Some("red"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys7_ci_on_main_that_never_finishes_raises_an_exception_without_retry() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| f.main_ci = CiStatus::Pending);
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "queued");
    w.advance(CI_TIMEOUT - Duration::from_secs(1));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "queued");
    assert!(w.fake.with(|f| f.inbox.is_empty()));

    w.advance(Duration::from_secs(1));
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "exception");
    w.fake.with(|f| {
        assert_eq!(f.inbox.len(), 1);
        let (_, title, body, options) = f.inbox.last().unwrap();
        assert!(title.contains("CI did not finish on main"), "{title}");
        assert!(
            body.contains("timed out waiting for CI on main at"),
            "{body}"
        );
        assert_eq!(options, &["drop"]);
        assert!(!body.contains("retry"), "{body}");
        assert!(f.closed.is_empty());
    });
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    assert_eq!(w.fake.with(|f| f.inbox.len()), 1);
    w.db.drop().await;
}

// ---- SYS-32: the handoff and the brief

#[tokio::test]
async fn sys32_a_reproduce_without_a_handoff_is_rejected_like_any_missing_output() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro().without_handoff());
    w.script_repro(repro().with_handoff("## State\nonly one section\n"));
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    let b = w.bug(id).await;
    assert_eq!(b.state, "exception");
    w.fake.with(|f| {
        assert!(f.pushes.is_empty());
        assert_eq!(
            f.runs[0].handoff.as_deref(),
            Some("docs/bugs/7/handoffs/reproduce.md")
        );
        assert!(
            f.runs[0]
                .prompt
                .contains("`docs/bugs/7/handoffs/reproduce.md`")
        );
        assert!(f.inbox[0].2.contains("docs/bugs/7/handoffs/reproduce.md"));
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_a_fix_without_a_handoff_is_rejected_and_the_pr_carries_both_handoffs() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix().without_handoff());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        // The first fix was refused with the reason as new input, the second one accepted.
        assert_eq!(f.runs.iter().filter(|r| r.step == Step::Fix).count(), 2);
        let body = &f.prs[0].1;
        assert!(body.contains("Fixes the bug reported in #7."), "{body}");
        let (a, b) = (
            body.find("## Handoff `docs/bugs/7/handoffs/reproduce.md`")
                .unwrap(),
            body.find("## Handoff `docs/bugs/7/handoffs/fix.md`")
                .unwrap(),
        );
        assert!(a < b);
        assert!(body.contains("### Reproduce #7") && body.contains("### Fix #7"));
        assert!(body.contains("Step fix."), "{body}");
    });
    let (text, step): (String, Option<String>) =
        sqlx::query_as("select handoff, handoff_step from bugs where id = $1")
            .bind(id)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert!(text.contains("## Next") && step.as_deref() == Some("fix"));
    w.db.drop().await;
}

// ---- SYS-38

#[tokio::test]
async fn sys38_a_held_plan_window_leaves_the_bug_unchanged_for_the_next_pass() {
    let w = world().await;
    let id = w.bug_id().await;
    let before = w.bug(id).await;
    w.fake
        .with(|f| f.hold_runs = Some("waiting: plan window at 88 %".into()));

    for _ in 0..3 {
        let err = w.lane.tick(id).await.unwrap_err();
        assert!(err.downcast_ref::<PlanWindowHeld>().is_some(), "{err:#}");
    }

    let after = w.bug(id).await;
    assert_eq!(after.state, before.state);
    assert_eq!(after.retries, before.retries);
    assert_eq!(after.detail, before.detail);
    w.fake.with(|f| {
        assert!(f.inbox.is_empty(), "no Inbox item");
        assert!(f.runs.is_empty());
    });

    // The window frees: the same bug goes on from where it was.
    w.fake.with(|f| f.hold_runs = None);
    w.script_repro(repro());
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "reproducing");
    w.db.drop().await;
}

// ---- SYS-54: a bug for a red acceptance test

#[tokio::test]
async fn sys54_the_marked_acceptance_test_counts_as_red_in_the_proof() {
    let w = world().await;
    let marker =
        "<!-- b42:acceptance feature=3 test=tests/acceptance/3/test_export.py::test_two_lines -->";
    w.fake
        .with(|s| s.issues[0].body = format!("The test is red.\n\n{marker}\n"));
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(ci_red(vec![
        failed_test("tests.test_model", "test_zero_discount"),
        failed_test("tests.acceptance.3.test_export", "test_two_lines"),
    ]));
    w.script_ci(ci_green());
    w.drive(id).await;
    let b = w.bug(id).await;
    assert_eq!(b.state, "done", "{b:?}");
    assert!(
        b.failing_tests
            .contains(&"tests/acceptance/3/test_export.py::test_two_lines".to_owned()),
        "{b:?}"
    );
    w.db.drop().await;
}

// ---- SYS-54: the marked test is green already

const ACCEPT_TEST: &str = "tests/acceptance/3/test_export.py::test_two_lines";

fn case(outcome: TestOutcome) -> TestCase {
    TestCase {
        classname: "tests.acceptance.3.test_export".into(),
        name: "test_two_lines".into(),
        outcome,
    }
}

/// A world whose one bug is marked with `ACCEPT_TEST`, and CI at the head of main.
async fn marked_world(main_ci: CiStatus, cases: Option<Vec<TestCase>>) -> World {
    let w = world().await;
    w.fake.with(|s| {
        s.issues[0].body = format!("Red. <!-- b42:acceptance feature=3 test={ACCEPT_TEST} -->");
        // Only the head is green or not; a sha taken from elsewhere reads as pending.
        s.main_ci = CiStatus::Pending;
        s.main_ci_at.insert("main0".into(), main_ci);
        s.ci_cases = cases;
    });
    w
}

/// The head of main turns green and its report shows the marked test as passed.
fn turn_green(w: &World) {
    w.fake.with(|s| {
        s.main_ci_at.insert("main0".into(), ci_green());
        s.ci_cases = Some(vec![case(TestOutcome::Passed)]);
    });
}

fn assert_closed_as_green(w: &World, b: &Bug) {
    assert_eq!(b.state, "done");
    w.fake.with(|f| {
        assert_eq!(f.closed.len(), 1);
        let (n, comment) = &f.closed[0];
        assert_eq!(*n, ISSUE);
        assert!(
            comment.contains("already green on `main` at main0"),
            "{comment}"
        );
        assert!(comment.contains(ACCEPT_TEST), "{comment}");
        assert!(f.inbox.is_empty());
    });
}

#[tokio::test]
async fn sys54_a_bug_whose_test_is_green_already_is_closed_without_a_run() {
    let w = marked_world(ci_green(), Some(vec![case(TestOutcome::Passed)])).await;
    let id = w.bug_id().await;
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_closed_as_green(&w, &w.bug(id).await);
    w.fake
        .with(|f| assert!(f.runs.is_empty() && f.pushes.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_absent_skipped_failed_pending_red_or_unreadable_is_not_green() {
    let passed = Some(vec![case(TestOutcome::Passed)]);
    let other = TestCase {
        name: "test_other".into(),
        ..case(TestOutcome::Passed)
    };
    let not_green = [
        // Absent: an Accept bug, whose test is on the unmerged branch.
        (ci_green(), Some(vec![other])),
        (ci_green(), Some(vec![case(TestOutcome::Skipped)])),
        (ci_green(), Some(vec![case(TestOutcome::Failed)])),
        (ci_green(), None),
        (CiStatus::Pending, passed.clone()),
        (red_on_new_test(), passed),
    ];
    for (main_ci, cases) in not_green {
        let w = marked_world(main_ci.clone(), cases.clone()).await;
        let id = w.bug_id().await;
        w.script_repro(repro());
        w.lane.tick(id).await.unwrap();
        let state = w.bug(id).await.state;
        assert_eq!(state, "reproducing", "{main_ci:?} {cases:?}");
        w.fake.with(|f| assert!(f.closed.is_empty()));
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys54_a_bug_without_the_marker_is_not_closed_by_a_green_main() {
    let w = world().await;
    w.fake
        .with(|s| s.ci_cases = Some(vec![case(TestOutcome::Passed)]));
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "reproducing");
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_cannot_reproduce_closes_the_bug_when_its_test_turned_green() {
    let w = marked_world(CiStatus::Pending, None).await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    // The reproduce test passes: the cause is fixed already.
    w.script_ci(ci_green());
    w.lane.tick(id).await.unwrap();
    turn_green(&w);
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_closed_as_green(&w, &w.bug(id).await);
    w.fake.with(|f| assert_eq!(f.runs.len(), 1));
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_a_red_bug_is_closed_before_its_first_fix_run() {
    let w = marked_world(CiStatus::Pending, None).await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "red");
    turn_green(&w);
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_closed_as_green(&w, &w.bug(id).await);
    w.fake.with(|f| assert_eq!(f.runs.len(), 1));
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_a_bug_with_a_pushed_fix_is_not_pulled_away() {
    let w = marked_world(CiStatus::Pending, None).await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "conflict".into(),
        })
    });
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(red_on_new_test());
    w.script_fix(fix());
    w.script_ci(ci_green());
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "fixing");
    turn_green(&w);
    // fixing, green, queued, and back to red after the queue failed: the fix step runs again.
    for state in ["green", "queued", "red"] {
        w.lane.tick(id).await.unwrap();
        assert_eq!(w.bug(id).await.state, state);
    }
    w.script_fix(fix());
    w.lane.tick(id).await.unwrap();
    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 3);
        assert!(f.closed.is_empty());
    });
    w.db.drop().await;
}

/// An accepted feature broke: its acceptance test and two story tests are red on main.
fn broken() -> Vec<FailedTest> {
    vec![
        failed_test("tests.acceptance.3.test_export", "test_two_lines"),
        failed_test("tests.test_story", "test_a"),
        failed_test("tests.test_story", "test_b"),
    ]
}

/// A marked bug whose reproduce run has been pushed; CI at its base `base0` is `base`.
async fn broken_world(base: CiStatus, branch_red: Vec<FailedTest>) -> (World, i64) {
    let w = marked_world(ci_red(broken()), None).await;
    w.fake.with(|s| {
        s.main_ci_at.insert("base0".into(), base);
        // The head's report: the added test passes beside what is red.
        let mut head = s.main_suite.clone();
        head.push(passing("tests.test_model", "test_zero_discount"));
        for f in &branch_red {
            head.retain(|c| c.classname != f.classname || c.name != f.name);
            head.push(TestCase {
                outcome: TestOutcome::Failed,
                ..passing(&f.classname, &f.name)
            });
        }
        s.reports.insert("sha1".into(), Report::Cases(head));
    });
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_ci(ci_red(branch_red));
    w.lane.tick(id).await.unwrap();
    (w, id)
}

#[tokio::test]
async fn sys54_a_break_that_turns_story_tests_red_too_goes_to_a_merged_fix() {
    let mut branch_red = broken();
    branch_red.push(failed_test("tests.test_model", "test_zero_discount"));
    let (w, id) = broken_world(ci_red(broken()), branch_red).await;
    w.script_fix(fix());
    w.script_ci(ci_green());
    w.fake.with(|s| {
        s.main_ci_at.insert("mergesha".into(), ci_green());
    });

    assert_eq!(w.drive(id).await, Outcome::Stopped);

    let b = w.bug(id).await;
    assert_eq!(b.state, "done");
    assert_eq!(b.merge_sha.as_deref(), Some("mergesha"));
    w.fake.with(|f| {
        assert!(f.inbox.is_empty());
        assert_eq!(f.runs.len(), 2);
        // The fix step is told of every red test.
        for t in ["test_two_lines", "test_story::test_a", "test_story::test_b"] {
            assert!(f.runs[1].prompt.contains(t), "{t}: {}", f.runs[1].prompt);
        }
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_a_test_green_at_the_base_and_a_run_without_proof_still_reject() {
    let mut new_red = broken();
    new_red.push(failed_test("tests.test_other", "test_c"));
    // Story tests only: neither the added nor the marked test is red.
    let foreign = broken().split_off(1);
    for branch_red in [new_red, foreign] {
        let (w, id) = broken_world(ci_red(broken()), branch_red).await;
        w.lane.tick(id).await.unwrap();
        let b = w.bug(id).await;
        assert_eq!((b.state.as_str(), b.retries), ("recorded", 1));
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys54_a_base_without_a_readable_report_proves_nothing() {
    let (w, id) = broken_world(ci_red(broken()), broken()).await;
    w.fake.with(|s| {
        s.reports
            .insert("base0".into(), Report::Missing("no artifact".into()));
    });
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "exception");
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_a_pending_base_is_waited_for_then_it_is_an_exception() {
    let (w, id) = broken_world(CiStatus::Pending, broken()).await;
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Waiting);
    w.fake.with(|s| {
        s.main_ci_at.insert("base0".into(), ci_red(broken()));
    });
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "red");
    w.db.drop().await;

    let (w, id) = broken_world(CiStatus::Pending, broken()).await;
    w.lane.tick(id).await.unwrap();
    w.advance(Duration::from_secs(31 * 60));
    w.lane.tick(id).await.unwrap();
    assert_eq!(w.bug(id).await.state, "exception");
    w.db.drop().await;
}

// ---- SYS-3 with a nextest report

#[tokio::test]
async fn sys3_a_rust_bug_is_proved_by_names_new_since_the_base() {
    let w = world().await;
    w.fake.with(|s| {
        s.config = Some("tests = [\"crates/*/tests/**\"]\n".into());
        s.main_suite = vec![passing("invoice::model", "vat_is_added")];
    });
    let id = w.bug_id().await;
    w.script_repro(StepScript::ok(vec![commit(
        "Reproduce #7",
        &[("crates/invoice/tests/model.rs", &["#[test]"])],
    )]));
    w.script_ci(ci_red(vec![failed_test("invoice::model", "zero_discount")]));
    w.lane.tick(id).await.unwrap();
    w.lane.tick(id).await.unwrap();
    let b = w.bug(id).await;
    assert_eq!(b.state, "red", "{}", b.detail);
    assert_eq!(b.repro_tests, ["invoice::model::zero_discount"]);
    assert_eq!(b.failing_tests, ["invoice::model::zero_discount"]);
    w.db.drop().await;
}

#[tokio::test]
async fn sys62_a_pull_request_sent_back_runs_fix_again_with_the_note_as_often_as_said() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    for _ in 0..3 {
        w.script_fix(fix());
    }
    w.script_ci(red_on_new_test());
    for _ in 0..3 {
        w.script_ci(ci_green());
    }
    let back = |note: &str| QueueEntryState {
        state: QueueState::SentBack,
        detail: note.into(),
    };
    w.fake
        .with(|f| f.queue_outcomes.extend([back("one"), back("two")]));
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        assert!(f.runs[2].prompt.contains("sent the pull request back: one"));
        assert!(f.runs[3].prompt.contains("sent the pull request back: two"));
        assert!(f.inbox.is_empty(), "no retry is used up");
        assert_eq!(f.prs.len(), 1);
    });
    w.db.drop().await;
}

/// The owner's note of bug 187: a send-back that asks for a test.
const ASKS_FOR_TEST: &str = "add one test: a negative subtotal keeps its sign";

/// A bug whose pull request is sent back once with [`ASKS_FOR_TEST`], after
/// which the fix step runs `after`, one script per run.
async fn sent_back_for_a_test(after: [StepScript; 2]) -> (World, i64) {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    for s in after {
        w.script_fix(s);
    }
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.script_ci(ci_green());
    w.fake.with(|f| {
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::SentBack,
            detail: ASKS_FOR_TEST.into(),
        })
    });
    (w, id)
}

#[tokio::test]
async fn sys62_a_send_back_that_asks_for_a_test_lets_the_fix_add_one() {
    let adds_test = StepScript::ok(vec![commit(
        "Fix #7: add the test the owner asked for",
        &[(
            "tests/test_negative.py",
            &["def test_negative_subtotal():", "    assert True"],
        )],
    )]);
    // As in bug 187: a rerun, if there is one, changes only the handoff.
    let only_handoff = StepScript::ok(vec![commit("Fix #7: handoff", &[])]);
    let (w, id) = sent_back_for_a_test([adds_test, only_handoff]).await;

    assert_eq!(w.drive(id).await, Outcome::Stopped);

    assert_eq!(w.bug(id).await.state, "done");
    w.fake.with(|f| {
        // Reproduce, fix, and the fix after the send-back: nothing rejected.
        assert_eq!(f.runs.len(), 3, "the new test was rejected");
        assert!(f.inbox.is_empty());
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys62_the_rerun_of_a_rejected_fix_still_has_the_owners_note() {
    let edits_repro_test = StepScript::ok(vec![commit(
        "Fix #7: weaken the reproduce test",
        &[(TEST_FILE, &["def test_zero_discount():", "    assert True"])],
    )]);
    let (w, id) = sent_back_for_a_test([edits_repro_test, fix()]).await;

    assert_eq!(w.drive(id).await, Outcome::Stopped);

    w.fake.with(|f| {
        assert_eq!(f.runs.len(), 4);
        // Reproduce, fix, rerun: the edit of the reproduce test is not pushed.
        assert_eq!(f.pushes.len(), 3);
        let rerun = &f.runs[3].prompt;
        assert!(rerun.contains("must not change test files"), "{rerun}");
        assert!(rerun.contains(ASKS_FOR_TEST), "{rerun}");
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys62_a_dropped_pull_request_stops_the_bug() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro());
    w.script_fix(fix());
    w.script_ci(red_on_new_test());
    w.script_ci(ci_green());
    w.fake.with(|f| {
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Dropped,
            detail: String::new(),
        })
    });
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.lane.tick(id).await.unwrap(), Outcome::Stopped);
    w.fake
        .with(|f| assert!(f.inbox.is_empty() && f.closed.is_empty()));
    w.db.drop().await;
}
