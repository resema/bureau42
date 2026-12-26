//! G4 B2 and B3 (SYS-47 to SYS-49): the Accept lane against the G3 fakes.

mod common;

use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test};
use b42_bug::ports::{
    CiStatus, FailReason, IssueForge, QueueEntryState, QueueState, Step, StepRequest, TestCase,
    TestOutcome,
};
use b42_feature::Outcome;
use b42_feature::accept::bug_marker;
use b42_feature::accept::{AcceptLane, AcceptRow, Ports, get, state};
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{AcceptStepper, Scheduler, StoryStepper};
use b42_feature::store;
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;
const TEST_FILE: &str = "tests/acceptance/3/test_export.py";
const CLASS: &str = "tests.acceptance.3.test_export";

fn case(classname: &str, outcome: TestOutcome) -> TestCase {
    TestCase {
        classname: classname.into(),
        name: "test_two_lines".into(),
        outcome,
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,

    lane: Arc<AcceptLane>,
    feature_id: i64,
}

fn ports(fake: &Arc<Fake>, design: &Arc<FakeDesign>) -> Ports {
    Ports {
        code: fake.clone(),
        runner: fake.clone(),
        queue: fake.clone(),
        inbox: design.clone(),
        host: design.clone(),
    }
}

/// A feature whose stories are all shipped: `built`, with its acceptance demo on the default
/// branch.
async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(
        &db.pool,
        repo_id,
        ISSUE,
        "Export as CSV",
        "Users want a CSV.",
    )
    .await
    .unwrap();
    let feature_id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'built' where id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.ci_cases = Some(vec![case(CLASS, TestOutcome::Passed)]);
        s.config = Some("never = [\"tests/acceptance/3/secret/**\"]\n".into());
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven rows a and b\nWhen exported\nThen the CSV has two lines\n"
                .into(),
        );
    });

    let lane = Arc::new(AcceptLane::new(
        db.pool.clone(),
        ports(&fake, &design),
        fake.clone(),
    ));
    World {
        db,
        fake,
        design,
        lane,
        feature_id,
    }
}

impl World {
    async fn row(&self) -> AcceptRow {
        get(&self.db.pool, self.feature_id).await.unwrap().unwrap()
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature_id)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    async fn tick(&self) -> Outcome {
        self.lane.tick(self.feature_id).await.unwrap()
    }

    async fn drive(&self) -> Outcome {
        for _ in 0..20 {
            let o = self.tick().await;
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("accept does not come to rest");
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    fn script(&self, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.accept.push_back(StepScript::ok(vec![commit(
                "Accept 3: Export as CSV",
                files,
            )]))
        });
    }

    fn good(&self) {
        self.script(&[(TEST_FILE, &["def test_two_lines():", "    assert True"])]);
    }

    fn ci(&self, results: Vec<CiStatus>) {
        self.fake.with(|f| f.ci_for_pushes.extend(results));
    }

    async fn bugs(&self) -> Vec<b42_bug::ports::Issue> {
        let repo = b42_bug::ports::RepoRef {
            id: 1,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        };
        self.fake.open_bugs(&repo).await.unwrap()
    }

    /// The row the bug lane keeps for `issue`, in `state`.
    async fn bug(&self, issue: i32, state: &str, detail: &str) {
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, body, state, detail) \
             select id, $1, 't', 'b', $2, $3 from repos \
             on conflict (repo_id, issue_number) do update set state = $2, detail = $3",
        )
        .bind(issue)
        .bind(state)
        .bind(detail)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    fn red(&self, names: &[&str]) -> CiStatus {
        ci_red(names.iter().map(|n| failed_test(CLASS, n)).collect())
    }

    fn hold_queue(&self) {
        self.fake.with(|f| {
            f.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::Queued,
                detail: String::new(),
            })
        });
    }
}

#[tokio::test]
async fn sys47_sys48_green_gives_accepted() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    // The one run: base is the default branch, no story, the handoff named, the demo in the pack.
    let runs = w.runs();
    assert_eq!(runs.len(), 1);
    let r = &runs[0];
    assert_eq!(r.step, Step::Accept);
    assert_eq!((r.base_branch.as_str(), r.story_id.clone()), ("main", None));
    assert_eq!(
        r.handoff.as_deref(),
        Some("docs/features/3/handoffs/accept.md")
    );
    let names: Vec<&str> = r.context_pack.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["00-acceptance-demo.md", "10-test-command.txt"]);
    assert!(r.context_pack[0].1.contains("Then the CSV has two lines"));
    assert!(r.prompt.contains("tests/acceptance/3/"));
    // One push, one pull request, one queue entry; the feature is `accepted`.
    assert_eq!(
        w.fake.with(|f| f.pushes.clone()),
        [("accept/3".to_string(), "sha1".to_string(), true)]
    );
    assert_eq!(
        w.fake
            .with(|f| f.prs.iter().map(|p| p.0.clone()).collect::<Vec<_>>()),
        ["Accept 3: Export as CSV"]
    );
    assert_eq!(
        w.fake.with(|f| f.enqueued.clone()),
        [(101, "accept/3".to_string())]
    );
    let a = w.row().await;
    assert_eq!(a.state, state::ACCEPTED);
    assert_eq!(a.test_files, [TEST_FILE]);
    assert_eq!(a.merge_sha.as_deref(), Some("mergesha"));
    assert_eq!(w.feature_state().await, "accepted");
    // Nothing more happens once accepted.
    assert_eq!(w.tick().await, Outcome::Stopped);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys48_the_feature_stays_built_until_the_queue_merged_and_main_is_green() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    w.hold_queue();
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.row().await.state, state::QUEUED);
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;

    // Merged, but `main` is red at the merge commit: an exception, still `built`.
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    w.fake.with(|f| {
        f.main_ci = ci_red(vec![failed_test("tests.test_x", "test_y")]);
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.row().await.state, state::EXCEPTION);
    assert_eq!(w.feature_state().await, "built");
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys47_a_write_outside_the_acceptance_folder_is_rejected_once_then_an_exception() {
    let w = world().await;
    let bad = [
        (TEST_FILE, &["def test_two_lines(): pass"][..]),
        ("src/export/csv.py", &["def write(): ..."][..]),
    ];
    w.script(&bad);
    w.script(&bad);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert!(!runs[0].prompt.contains("previous attempt"));
    // The rerun gets the reason as new input (a different prompt, so the runner accepts it).
    assert!(
        runs[1]
            .prompt
            .contains("Your previous attempt was rejected")
    );
    assert!(runs[1].prompt.contains("outside the acceptance folder"));
    assert!(runs[1].prompt.contains("src/export/csv.py"));
    assert_ne!(runs[0].prompt, runs[1].prompt);
    let a = w.row().await;
    assert_eq!(a.state, state::EXCEPTION);
    assert!(a.detail.contains("src/export/csv.py"), "{}", a.detail);
    assert!(w.fake.with(|f| f.pushes.is_empty()));
    assert_eq!(w.feature_state().await, "built");
    assert_eq!(w.design.of_kind("exception").len(), 1);

    // `retry` runs the step again with the text and the note; `drop` leaves the feature `built`.
    let item = w.design.of_kind("exception")[0];
    w.design.answer(item, "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.row().await.state, state::DROPPED);
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

#[tokio::test]
async fn sys47_a_never_path_and_an_empty_result_are_rejected() {
    let w = world().await;
    w.script(&[("tests/acceptance/3/secret/k.py", &["x"])]);
    w.good();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert!(w.runs()[1].prompt.contains("never to change"));
    w.db.drop().await;

    let w = world().await;
    w.script(&[]);
    w.good();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert!(w.runs()[1].prompt.contains("no acceptance test"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys9_an_identical_rerun_is_refused_and_raises_an_exception() {
    let w = world().await;
    w.fake.with(|f| {
        f.accept.push_back(StepScript::failed(
            FailReason::SameInput,
            "same input as run 4",
        ))
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    let a = w.row().await;
    assert_eq!(a.state, state::EXCEPTION);
    assert!(a.detail.contains("same input"));
    // Refused: no second run, no rerun on its own.
    assert_eq!(w.runs().len(), 1);
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs().len(), 1);
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

#[tokio::test]
async fn sys47_a_failed_agent_run_is_rerun_once() {
    let w = world().await;
    w.fake.with(|f| {
        f.accept
            .push_back(StepScript::failed(FailReason::AgentError, "agent crashed"))
    });
    w.good();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert!(w.runs()[1].prompt.contains("agent crashed"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys47_ci_red_outside_a_scenario_is_a_rejected_result_with_one_rerun() {
    let w = world().await;
    w.good();
    w.good();
    // The file does not run: red with no failing test named, then green after the rerun.
    w.ci(vec![ci_red(vec![]), ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert!(w.runs()[1].prompt.contains("does not run"));
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

/// Owner decision 2026-12-25: green with no evidence of a test that ran is rejected, rerun once,
/// then an exception; no pull request.
#[tokio::test]
async fn sys47_green_without_an_acceptance_test_that_ran_is_rejected() {
    use TestOutcome::{Failed, Passed, Skipped};
    let story = "tests.test_export";
    for (cases, why) in [
        (None, "no evidence that a test ran"),
        (Some(vec![]), "no test in tests/acceptance/3/"),
        (
            Some(vec![case(story, Passed)]),
            "no test in tests/acceptance/3/",
        ),
        (
            Some(vec![case(story, Passed), case(CLASS, Skipped)]),
            "no test in tests/acceptance/3/",
        ),
        (
            Some(vec![case("tests.acceptance.3.test_other", Passed)]),
            "passed in: tests/acceptance/3/test_export.py",
        ),
        (
            Some(vec![case(CLASS, Passed), case(CLASS, Failed)]),
            "names failing acceptance tests",
        ),
    ] {
        let w = world().await;
        w.good();
        w.good();
        w.ci(vec![ci_green(), ci_green()]);
        w.fake.with(|s| s.ci_cases = cases.clone());
        assert_eq!(w.drive().await, Outcome::Waiting, "{cases:?}");
        let a = w.row().await;
        assert_eq!(a.state, state::EXCEPTION, "{cases:?}");
        assert!(a.detail.contains(why), "{}", a.detail);
        let runs = w.runs();
        assert_eq!(runs.len(), 2);
        assert!(runs[1].prompt.contains(why), "{}", runs[1].prompt);
        assert!(w.fake.with(|f| f.prs.is_empty() && f.enqueued.is_empty()));
        assert_eq!(w.feature_state().await, "built");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys49_a_red_scenario_opens_one_bug_per_test_and_accept_reruns_after_the_fix() {
    let w = world().await;
    w.good();
    w.good();
    let red = w.red(&["test_two_lines", "test_header", "test_two_lines"]);
    w.ci(vec![red, ci_green()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let a = w.row().await;
    assert_eq!(a.state, state::FIXING);
    let bugs = w.bugs().await;
    assert_eq!(
        a.bug_issues,
        bugs.iter().map(|b| b.number).collect::<Vec<_>>()
    );
    assert_eq!(bugs.len(), 2);
    let b = &bugs[1];
    assert!(b.title.ends_with(&format!("{TEST_FILE}::test_two_lines")));
    let marker = bug_marker(ISSUE, &format!("{TEST_FILE}::test_two_lines"));
    assert_eq!(
        marker,
        "<!-- b42:acceptance feature=3 test=tests/acceptance/3/test_export.py::test_two_lines -->"
    );
    for part in [&marker[..], "Then the CSV has two lines", "assert 1 == 2"] {
        assert!(b.body.contains(part), "{part}: {}", b.body);
    }
    // Not rejected, no pull request, nothing for the owner.
    assert_eq!(w.runs().len(), 1);
    assert!(w.fake.with(|f| f.prs.is_empty()));
    assert!(w.design.of_kind("exception").is_empty());

    // A second pass, also of a restarted daemon, opens nothing and runs nothing: the bug lane
    // has not taken the issues in, then works on them, then has one left.
    let restarted = AcceptLane::new(w.db.pool.clone(), ports(&w.fake, &w.design), w.fake.clone());
    for (state, detail) in [("recorded", ""), ("exception", "CI did not finish")] {
        assert_eq!(
            restarted.tick(w.feature_id).await.unwrap(),
            Outcome::Waiting
        );
        w.bug(bugs[0].number, "done", "").await;
        w.bug(bugs[1].number, state, detail).await;
    }
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.bugs().await.len(), 2);
    assert_eq!(w.runs().len(), 1);

    // All fixed: Accept runs again and accepts.
    w.bug(bugs[1].number, "done", "").await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.runs().len(), 2);
    assert_eq!(w.feature_state().await, "accepted");
    assert!(w.design.of_kind("exception").is_empty());
    w.db.drop().await;
}

/// A daemon that died after opening the issue, before saving the row: the marker finds it.
#[tokio::test]
async fn sys49_no_second_issue_while_one_with_the_marker_is_open() {
    let w = world().await;
    w.good();
    w.ci(vec![w.red(&["test_two_lines"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let first = w.row().await.bug_issues;
    sqlx::query("update accepts set state = 'testing', red_rounds = 0, bug_issues = '{}'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.row().await.bug_issues, first);
    assert_eq!(w.bugs().await.len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys49_a_second_red_round_is_one_inbox_exception() {
    let w = world().await;
    w.good();
    w.good();
    w.good();
    let (first, second) = (w.red(&["test_two_lines"]), w.red(&["test_header"]));
    w.ci(vec![first, second, ci_green()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let issue = w.row().await.bug_issues[0];
    w.bug(issue, "done", "").await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.tick().await, Outcome::Waiting);
    let a = w.row().await;
    assert_eq!(a.state, state::EXCEPTION);
    assert!(a.detail.contains("red again"), "{}", a.detail);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    assert_eq!(w.bugs().await.len(), 1);
    assert_eq!(w.feature_state().await, "built");

    // `retry` starts over: a new run, and a red one may open bugs again.
    w.design
        .answer(w.design.of_kind("exception")[0], "retry", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.row().await.red_rounds, 0);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

#[tokio::test]
async fn sys49_a_dropped_bug_is_an_inbox_exception() {
    let w = world().await;
    w.good();
    w.ci(vec![w.red(&["test_two_lines"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let issue = w.row().await.bug_issues[0];
    w.bug(issue, "exception", "dropped").await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    let a = w.row().await;
    assert_eq!(a.state, state::EXCEPTION);
    assert!(
        a.detail.contains(&format!("#{issue} was dropped")),
        "{}",
        a.detail
    );
    assert_eq!(w.design.of_kind("exception").len(), 1);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys47_a_feature_without_an_acceptance_demo_raises_an_exception() {
    let w = world().await;
    w.fake.with(|f| {
        f.files
            .insert("docs/features/3/feature.md".into(), "# F\n".into());
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.row().await.state, state::EXCEPTION);
    assert!(w.runs().is_empty());
    w.db.drop().await;
}

struct NoStories;

#[async_trait]
impl StoryStepper for NoStories {
    async fn tick(&self, _f: i64, _s: &str) -> anyhow::Result<Outcome> {
        Ok(Outcome::Stopped)
    }
}

#[tokio::test]
async fn the_scheduler_pass_drives_a_built_feature_to_accepted() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    let sched = Scheduler::new(
        w.db.pool.clone(),
        w.fake.clone(),
        w.design.clone(),
        Arc::new(NoStories),
        2.0,
    )
    .with_acceptor(w.lane.clone() as Arc<dyn AcceptStepper>);
    let repo_id: i64 = sqlx::query_scalar("select id from repos")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    sched.run_repo(repo_id).await.unwrap();
    sched.idle().await;
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

/// Owner decision 2026-12-25: `retry` after a red `main` reads CI at the merge commit again; the
/// pull request is merged, so it is not queued a second time.
#[tokio::test]
async fn sys48_retry_after_a_red_main_rechecks_ci_and_does_not_enqueue_again() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    w.fake.with(|f| {
        f.main_ci = ci_red(vec![failed_test("tests.test_x", "test_y")]);
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    let item = w.design.of_kind("exception")[0];
    w.fake.with(|f| f.main_ci = ci_green());
    w.design.answer(item, "retry", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 1);
    assert_eq!(w.runs().len(), 1);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

/// Owner decision 2026-12-25: a failed or cancelled queue entry is queued again once; the second
/// failure is the owner's, and `retry` counts afresh.
#[tokio::test]
async fn sys48_a_failed_queue_entry_is_queued_again_once_then_an_exception() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    let entry = |state| QueueEntryState {
        state,
        detail: "conflict".into(),
    };
    w.fake.with(|f| {
        f.queue_outcomes.extend([
            entry(QueueState::Failed),
            entry(QueueState::Cancelled),
            entry(QueueState::Failed),
        ])
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 2);
    assert_eq!(w.row().await.state, state::EXCEPTION);
    let items = w.design.of_kind("exception");
    assert_eq!(items.len(), 1);
    // After `retry`: the third entry fails, the fourth merges, with no second item.
    w.design.answer(items[0], "retry", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 4);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    assert_eq!(w.runs().len(), 1);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

/// Owner decision 2026-12-25: a red acceptance test at the merge commit is the monitor's bug, not
/// an exception; a green head of `main` accepts.
#[tokio::test]
async fn sys54_a_red_acceptance_test_after_the_merge_waits_for_the_fix() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    let red = w.red(&["test_two_lines"]);
    w.fake.with(|f| {
        f.main_ci = red.clone();
        f.main_ci_at.insert("mergesha".into(), red.clone());
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    let a = w.row().await;
    assert_eq!(a.state, state::QUEUED);
    assert!(a.detail.contains("monitor's bug"), "{}", a.detail);
    assert!(w.design.of_kind("exception").is_empty());
    assert!(w.bugs().await.is_empty());
    assert_eq!(w.feature_state().await, "built");

    w.fake.with(|f| f.main_ci = ci_green());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature_state().await, "accepted");
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 1);
    w.db.drop().await;
}

/// A row that waits in an exception raised before the monitor: `retry` takes the new path.
#[tokio::test]
async fn sys54_retry_of_an_older_red_main_exception_waits_for_the_fix() {
    let w = world().await;
    w.good();
    w.ci(vec![ci_green()]);
    w.fake.with(|f| {
        f.main_ci = ci_red(vec![failed_test("tests.test_x", "test_y")]);
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    let item = w.design.of_kind("exception")[0];
    let red = w.red(&["test_two_lines"]);
    w.fake.with(|f| f.main_ci = red);
    w.design.answer(item, "retry", None);
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.row().await.state, state::QUEUED);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.fake.with(|f| f.main_ci = ci_green());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

#[tokio::test]
async fn sys49_a_bug_closed_before_the_bug_lane_took_it_in_is_dropped() {
    let w = world().await;
    w.good();
    w.ci(vec![w.red(&["test_two_lines"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let issue = w.row().await.bug_issues[0];
    w.fake.with(|f| f.issues.clear());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let a = w.row().await;
    assert_eq!(a.state, state::EXCEPTION);
    assert!(
        a.detail.contains(&format!("#{issue} was dropped")),
        "{}",
        a.detail
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys62_an_acceptance_sent_back_runs_accept_again_and_a_drop_stops_it() {
    let w = world().await;
    w.good();
    w.good();
    w.ci(vec![ci_green(), ci_green()]);
    w.fake.with(|f| {
        f.queue_outcomes.extend([
            QueueEntryState {
                state: QueueState::SentBack,
                detail: "leave the config".into(),
            },
            QueueEntryState {
                state: QueueState::Dropped,
                detail: String::new(),
            },
        ])
    });
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.row().await.state, state::DROPPED);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert!(runs[1].prompt.contains("leave the config"));
    assert!(w.design.of_kind("exception").is_empty());
    w.db.drop().await;
}
