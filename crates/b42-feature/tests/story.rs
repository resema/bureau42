mod common;

use b42_bug::fakes::merge_commit;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test, passing};
use b42_bug::ports::{
    CiStatus, FailReason, QueueEntryState, QueueState, Report, Step, StepRequest, TestCase,
    TestOutcome,
};
use b42_feature::Outcome;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane, StoryRow, check_satisfied, get, state};
use common::TestDb;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ISSUE: i32 = 3;
const TEST_FILE: &str = "tests/test_export.py";
const CODE_FILE: &str = "src/export/csv.py";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: StoryLane,
    feature_id: i64,
}

fn plan() -> Vec<Story> {
    vec![Story {
        n: None,
        builds: vec![],
        id: "writer".into(),
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), TEST_FILE.into()],
        spec: "Write rows as CSV.".into(),
        changes_tests: vec![],
    }]
}

/// A feature that G2 has cut and merged, with one story that B1 has made `ready`. The repo has a
/// `never:` path inside the story's paths.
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
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    load_stories(&db.pool, feature_id, &plan()).await.unwrap();
    sqlx::query("update stories set state = 'ready' where feature_id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.main_suite = vec![
            passing("tests.test_old", "test_was_green"),
            passing("tests.test_render", "test_empty"),
            passing("tests.test_render", "test_other"),
        ];
        s.config = Some("never = [\"src/export/secret/**\"]\n".into());
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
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
    World {
        db,
        fake,
        design,
        lane,
        feature_id,
    }
}

impl World {
    async fn story(&self) -> StoryRow {
        get(&self.db.pool, self.feature_id, "writer")
            .await
            .unwrap()
            .unwrap()
    }

    async fn tick(&self) -> Outcome {
        self.lane.tick(self.feature_id, "writer").await.unwrap()
    }

    /// Tick until the lane stops advancing.
    async fn drive(&self) -> Outcome {
        for _ in 0..20 {
            let o = self.tick().await;
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("story does not come to rest");
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    /// CI results of the next pushes, in order.
    fn ci(&self, results: Vec<CiStatus>) {
        self.fake.with(|f| f.ci_for_pushes.extend(results));
    }

    fn test_script(&self, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.test.push_back(StepScript::ok(vec![commit(
                "Test 3/writer: CSV writer",
                files,
            )]))
        });
    }

    fn build_script(&self, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.build.push_back(StepScript::ok(vec![commit(
                "Build 3/writer: CSV writer",
                files,
            )]))
        });
    }

    async fn shipped_at(&self) -> bool {
        sqlx::query_scalar("select shipped_at is not null from stories where feature_id = $1 and story_id = 'writer'")
            .bind(self.feature_id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    fn test_script_for(&self, id: &str, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.test
                .push_back(StepScript::ok(vec![commit(&format!("Test 3/{id}"), files)]))
        });
    }

    fn build_script_for(&self, id: &str, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.build.push_back(StepScript::ok(vec![commit(
                &format!("Build 3/{id}"),
                files,
            )]))
        });
    }

    fn good_test(&self) {
        self.test_script(&[(TEST_FILE, &["def test_writes_rows():", "    assert False"])]);
    }

    /// The next queue entry stays in line, so the story rests `queued`.
    fn hold_queue(&self) {
        self.fake.with(|f| {
            f.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::Queued,
                detail: String::new(),
            })
        });
    }

    /// The next queue entry ends `failed` with `detail`.
    fn queue_fails(&self, detail: &str) {
        self.fake.with(|f| {
            f.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::Failed,
                detail: detail.into(),
            })
        });
    }

    /// A Resolve run that merges `main` and leaves `files` different from it.
    fn resolve_script(&self, files: &[(&str, &[&str])]) {
        self.fake.with(|f| {
            f.resolve.push_back(StepScript::ok(vec![merge_commit(
                "Merge main into story/3/writer",
                files,
                "main0",
            )]))
        });
    }

    /// Run the story through Test and Build to the open pull request, not yet queued.
    async fn until_green(&self) {
        self.good_test();
        self.good_build();
        self.ci(vec![red_ok(), ci_green()]);
        for _ in 0..20 {
            if self.story().await.state == state::GREEN {
                return;
            }
            self.tick().await;
        }
        panic!("story does not turn green");
    }

    fn good_build(&self) {
        self.build_script(&[(CODE_FILE, &["def write(rows): ..."])]);
    }
}

fn red_ok() -> CiStatus {
    ci_red(vec![failed_test("tests.test_export", "test_writes_rows")])
}

#[tokio::test]
async fn sys35_sys36_a_story_goes_red_then_green_and_opens_one_pr() {
    let w = world().await;
    w.good_test();
    w.good_build();
    w.ci(vec![red_ok(), ci_green()]);
    // The queue holds the entry, so the story rests `queued`.
    w.hold_queue();
    assert_eq!(w.drive().await, Outcome::Waiting);

    let s = w.story().await;
    assert_eq!(s.state, state::QUEUED);
    assert_eq!(s.branch.as_deref(), Some("story/3/writer"));
    assert_eq!(s.pr_number, Some(101));
    assert_eq!(s.test_ids, [format!("{TEST_FILE}::test_writes_rows")]);
    assert_eq!(s.failing_tests, [format!("{TEST_FILE}::test_writes_rows")]);
    assert!(s.red_ci_url.is_some() && s.green_ci_url.is_some());

    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].step, runs[1].step), (Step::Test, Step::Build));
    assert_eq!(runs[0].story_id.as_deref(), Some("writer"));
    assert_eq!(runs[0].bug_id, w.feature_id);
    // Test starts from the default branch, Build from the story branch (SYS-36).
    assert_eq!(runs[0].base_branch, "main");
    assert_eq!(runs[1].base_branch, "story/3/writer");
    assert_eq!(
        runs[0].handoff.as_deref(),
        Some("docs/features/3/handoffs/writer-test.md")
    );
    assert_eq!(
        runs[1].handoff.as_deref(),
        Some("docs/features/3/handoffs/writer-build.md")
    );
    assert!(runs[0].prompt.contains("`Test 3/writer: CSV writer`"));
    assert!(runs[0].prompt.contains("Write rows as CSV."));
    assert!(
        runs[0]
            .context_pack
            .iter()
            .any(|(n, c)| n == "10-feature.md" && c.contains("Then c"))
    );
    // Build gets the failing test and the red CI text as its input.
    assert!(
        runs[1]
            .prompt
            .contains(&format!("{TEST_FILE}::test_writes_rows"))
    );

    w.fake.with(|f| {
        // The Test branch replaces an earlier attempt, Build only adds.
        assert_eq!(
            f.pushes
                .iter()
                .map(|p| (p.0.as_str(), p.2))
                .collect::<Vec<_>>(),
            [("story/3/writer", true), ("story/3/writer", false)]
        );
        assert_eq!(f.prs.len(), 1);
        let (title, body) = &f.prs[0];
        assert_eq!(title, "F3.1 writer: CSV writer");
        assert!(body.contains("Red proof:") && body.contains("Green proof:"));
        // The brief holds this story's two handoffs and no other.
        assert!(
            body.contains("## Handoff `docs/features/3/handoffs/writer-test.md`"),
            "{body}"
        );
        assert!(
            body.contains("## Handoff `docs/features/3/handoffs/writer-build.md`"),
            "{body}"
        );
        // B3: the one pull request is queued once, from the story branch.
        assert_eq!(f.enqueued, [(101, "story/3/writer".to_string())]);
    });
    // A queued story waits; the pull request is not queued again.
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 1);
    assert_eq!(w.fake.with(|f| f.prs.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_test_commit_touching_non_test_files_is_rejected_then_rerun_with_the_reason() {
    let w = world().await;
    // Inside the story's paths, but not a test path.
    w.test_script(&[
        (TEST_FILE, &["def test_writes_rows():"]),
        (CODE_FILE, &["x = 1"]),
    ]);
    w.good_test();
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.retries), (state::READY, 1));
    assert!(
        s.input
            .as_deref()
            .unwrap()
            .contains("may only touch the test paths")
    );
    assert!(s.red_sha.is_none());
    assert_eq!(w.fake.with(|f| f.pushes.len()), 0);

    // The rerun carries the reason as new input and then passes.
    assert_eq!(w.tick().await, Outcome::Advanced);
    let runs = w.runs();
    assert!(
        runs[1]
            .prompt
            .contains("Your previous attempt was rejected")
    );
    assert!(runs[1].prompt.contains("may only touch the test paths"));
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.retries), (state::TESTING, 1));
    // The count goes back to 0 only when the red proof holds.
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_test_commit_without_a_test_is_rejected() {
    let w = world().await;
    w.test_script(&[(TEST_FILE, &["x = 1"])]);
    w.fake.with(|f| {
        f.reports.insert(
            "base0".into(),
            Report::Cases(
                [
                    f.main_suite.clone(),
                    vec![passing("tests.test_export", "test_writes_rows")],
                ]
                .concat(),
            ),
        )
    });
    w.ci(vec![red_ok()]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("adds no test"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_new_test_that_passes_on_the_test_commit_is_rejected() {
    let w = world().await;
    w.good_test();
    w.fake.with(|f| {
        let mut head = vec![passing("tests.test_export", "test_already_green")];
        head.push(TestCase {
            outcome: TestOutcome::Failed,
            ..passing("tests.test_export", "test_writes_rows")
        });
        f.reports.insert("sha1".into(), Report::Cases(head));
    });
    w.ci(vec![red_ok()]);
    let e = rejection(&w).await;
    assert!(
        e.contains("do not: tests/test_export.py::test_already_green"),
        "{e}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_the_base_report_is_waited_for_and_without_one_the_story_stops() {
    let w = world().await;
    w.good_test();
    w.ci(vec![red_ok()]);
    w.fake.with(|f| {
        f.reports.insert("base0".into(), Report::Pending);
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Waiting);
    w.fake.with(|f| {
        f.reports
            .insert("base0".into(), Report::Missing("expired".into()));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(s.resume_state.as_deref(), Some(state::READY));
    assert!(s.detail.contains("expired"), "{}", s.detail);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_ci_red_on_other_tests_than_the_added_ones_is_rejected() {
    let w = world().await;
    w.good_test();
    w.good_test();
    // The second run's added test passes, so only an old one is red.
    w.fake.with(|f| {
        let head = vec![
            passing("tests.test_export", "test_writes_rows"),
            TestCase {
                outcome: TestOutcome::Failed,
                ..passing("tests.test_old", "test_was_green")
            },
        ];
        f.reports.insert("sha2".into(), Report::Cases(head));
    });
    w.ci(vec![
        ci_red(vec![
            failed_test("tests.test_export", "test_writes_rows"),
            failed_test("tests.test_old", "test_was_green"),
        ]),
        ci_red(vec![failed_test("tests.test_old", "test_was_green")]),
    ]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    // Second rejection: the exception (no further rerun).
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(s.resume_state.as_deref(), Some(state::READY));
    assert!(
        s.detail.contains("did not add") && s.detail.contains("tests.test_old::test_was_green"),
        "{}",
        s.detail
    );
    assert!(!s.detail.contains("reproduce"));
    let items = w.design.of_kind("exception");
    assert_eq!(items.len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_ci_green_on_the_test_commit_is_rejected() {
    let w = world().await;
    w.good_test();
    w.ci(vec![ci_green()]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("do not fail"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_build_commit_changing_a_test_file_is_rejected_then_rerun() {
    let w = world().await;
    w.good_test();
    // Inside the story's paths, and the Test step's own file.
    w.build_script(&[
        (CODE_FILE, &["x = 1"]),
        (TEST_FILE, &["def test_writes_rows():", "    pass"]),
    ]);
    w.good_build();
    w.ci(vec![red_ok(), ci_green()]);
    // Test, red proof, Build (rejected).
    for _ in 0..3 {
        assert_eq!(w.tick().await, Outcome::Advanced);
    }
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.retries), (state::BUILDING, 1));
    assert!(s.green_sha.is_none());
    assert!(
        s.input
            .as_deref()
            .unwrap()
            .contains("must not change test files"),
        "{:?}",
        s.input
    );
    assert_eq!(
        w.fake.with(|f| f.pushes.len()),
        1,
        "the rejected Build is not pushed"
    );

    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    assert!(runs[2].prompt.contains("must not change test files"));
    assert_eq!(w.story().await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_second_build_that_changes_a_test_raises_an_exception_and_retry_goes_on() {
    let w = world().await;
    w.good_test();
    let bad = [(TEST_FILE, &["def test_writes_rows():", "    pass"][..])];
    w.build_script(&bad);
    w.build_script(&bad);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(s.resume_state.as_deref(), Some(state::BUILDING));
    let items = w.design.of_kind("exception");
    assert_eq!(items.len(), 1);
    // Nothing runs while the owner has not answered.
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs().len(), 3);

    // Retry with a note: Build runs again with the reason and the note as new input.
    w.design.answer(items[0], "retry", Some("use csv.writer"));
    w.good_build();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    assert!(runs[3].prompt.contains("use csv.writer"));
    assert!(runs[3].prompt.contains("must not change test files"));
    assert_eq!(w.story().await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_file_outside_the_story_paths_is_rerun_once_then_an_exception() {
    let w = world().await;
    w.good_test();
    w.build_script(&[("src/other.py", &["x = 1"])]);
    w.build_script(&[(CODE_FILE, &["ok = 1"]), ("README.md", &["x"])]);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("outside the story's paths") && s.detail.contains("README.md"));
    // The first violation went back as new input of the rerun.
    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    assert!(runs[2].prompt.contains("outside the story's paths"));
    assert!(runs[2].prompt.contains("src/other.py"));
    assert_eq!(w.fake.with(|f| f.prs.len()), 0);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    // The Inbox text says what happened and what each option does.
    w.design.with(|d| {
        let item = &d.items[0];
        assert!(item.1.contains("story writer") && item.2.contains("story paths violated"));
        assert_eq!(item.4, ["retry", "drop"]);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_test_commit_outside_the_story_paths_is_rejected() {
    let w = world().await;
    // A test path, but not one of this story's paths: it belongs to a sibling story.
    w.test_script(&[("tests/test_other.py", &["def test_other():"])]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("tests/test_other.py"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_never_path_is_rejected_and_dropping_the_exception_drops_the_story() {
    let w = world().await;
    w.good_test();
    let never = [("src/export/secret/key.py", &["x = 1"][..])];
    w.build_script(&never);
    w.build_script(&never);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(
        s.detail
            .contains("never to change: src/export/secret/key.py"),
        "{}",
        s.detail
    );
    assert!(w.runs()[2].prompt.contains("never to change"));

    let item = w.design.of_kind("exception")[0];
    w.design.answer(item, "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.story().await.state, state::DROPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn bug155_the_item_that_offers_drop_names_the_stories_that_depend_on_the_story() {
    let w = world().await;
    // `importer` depends on `writer` directly, `archiver` through `importer`.
    for (position, id, after) in [(1, "importer", "writer"), (2, "archiver", "importer")] {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec) \
             values ($1, $2, $3, $2, array[$4], '{src/**}', 'spec')",
        )
        .bind(w.feature_id)
        .bind(id)
        .bind(position)
        .bind(after)
        .execute(&w.db.pool)
        .await
        .unwrap();
    }
    w.good_test();
    let never = [("src/export/secret/key.py", &["x = 1"][..])];
    w.build_script(&never);
    w.build_script(&never);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);

    let (_, _, _, body, options) = w.design.with(|d| d.items[0].clone());
    assert!(options.iter().any(|o| o == "drop"), "{options:?}");
    assert!(
        body.contains("importer") && body.contains("archiver"),
        "{body}"
    );
    assert!(body.contains("cannot be accepted"), "{body}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys9_a_same_input_refusal_is_an_exception_not_a_rerun() {
    let w = world().await;
    w.fake.with(|f| {
        f.test.push_back(StepScript::failed(
            FailReason::SameInput,
            "same input as run 4",
        ))
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_failed_agent_run_is_rerun_once() {
    let w = world().await;
    w.fake.with(|f| {
        f.test
            .push_back(StepScript::failed(FailReason::AgentError, "agent crashed"))
    });
    w.good_test();
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::TESTING);
    assert!(w.runs()[1].prompt.contains("agent crashed"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_ci_red_after_build_reruns_build_with_the_ci_output() {
    let w = world().await;
    w.good_test();
    w.good_build();
    w.good_build();
    w.ci(vec![
        red_ok(),
        ci_red(vec![failed_test("tests.test_export", "test_writes_rows")]),
        ci_green(),
    ]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    assert!(runs[2].prompt.contains("assert 1 == 2"));
    // The rerun builds on the story branch, which already holds the first Build.
    assert_eq!(runs[2].base_branch, "story/3/writer");
    assert_eq!(w.story().await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_red_ci_on_a_test_outside_the_story_names_it_when_build_cannot_fix_it() {
    let w = world().await;
    w.good_test();
    w.good_build();
    // Build reruns with the red output and changes nothing: it may not touch the old test.
    w.fake.with(|f| f.build.push_back(StepScript::ok(vec![])));
    w.ci(vec![
        red_ok(),
        ci_red(vec![failed_test(
            "tests.test_gift_wrap_fee",
            "test_totals_unchanged",
        )]),
    ]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    let d = &s.detail;
    assert!(d.contains("tests/test_gift_wrap_fee.py"), "{d}");
    assert!(d.contains("test_totals_unchanged"), "{d}");
    assert!(
        d.contains("not written by this story and lie outside its paths"),
        "{d}"
    );
    assert!(d.contains("Build may not change tests (SYS-35)"), "{d}");
    assert!(d.contains("The Build step produced no commit."), "{d}");
    assert!(!d.contains("step step"), "{d}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_pending_ci_waits_and_times_out_into_an_exception() {
    let db_world = world().await;
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let lane = StoryLane::new(
        db_world.db.pool.clone(),
        Ports {
            code: db_world.fake.clone(),
            runner: db_world.fake.clone(),
            queue: db_world.fake.clone(),
            inbox: db_world.design.clone(),
            host: db_world.design.clone(),
        },
    )
    .with_clock(Arc::new(move || *clock.lock().unwrap()));
    db_world.good_test();
    // No CI result for the push: pending.
    assert_eq!(
        lane.tick(db_world.feature_id, "writer").await.unwrap(),
        Outcome::Advanced
    );
    assert_eq!(
        lane.tick(db_world.feature_id, "writer").await.unwrap(),
        Outcome::Waiting
    );
    *now.lock().unwrap() += Duration::from_secs(29 * 60);
    assert_eq!(
        lane.tick(db_world.feature_id, "writer").await.unwrap(),
        Outcome::Waiting
    );
    *now.lock().unwrap() += Duration::from_secs(2 * 60);
    assert_eq!(
        lane.tick(db_world.feature_id, "writer").await.unwrap(),
        Outcome::Advanced
    );
    let s = db_world.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("timed out waiting for CI"));
    db_world.db.drop().await;
}

/// B1's scheduler holds the lane as a `StoryStepper`: the adapter must behave as `tick`.
#[tokio::test]
async fn wiring_a_ready_story_advances_to_testing_through_the_stepper() {
    use b42_feature::sched::StoryStepper;
    let w = world().await;
    w.good_test();
    w.ci(vec![red_ok()]);
    let stepper: Arc<dyn StoryStepper> = Arc::new(StoryLane::new(
        w.db.pool.clone(),
        Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            queue: w.fake.clone(),
            inbox: w.design.clone(),
            host: w.design.clone(),
        },
    ));
    assert!(stepper.enabled());
    assert_eq!(
        stepper.tick(w.feature_id, "writer").await.unwrap(),
        Outcome::Advanced
    );
    assert_eq!(w.story().await.state, state::TESTING);
    w.db.drop().await;
}

#[tokio::test]
async fn wiring_a_failing_story_goes_to_exception_with_its_own_inbox_item() {
    use b42_feature::sched::StoryStepper;
    let w = world().await;
    w.good_test();
    let never = [("src/export/secret/key.py", &["x = 1"][..])];
    w.build_script(&never);
    w.build_script(&never);
    w.ci(vec![red_ok()]);
    let stepper: Arc<dyn StoryStepper> = Arc::new(StoryLane::new(
        w.db.pool.clone(),
        Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            queue: w.fake.clone(),
            inbox: w.design.clone(),
            host: w.design.clone(),
        },
    ));
    for _ in 0..20 {
        if stepper.tick(w.feature_id, "writer").await.unwrap() != Outcome::Advanced {
            break;
        }
    }
    assert_eq!(w.story().await.state, state::EXCEPTION);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys36_a_green_story_is_queued_and_ships_when_the_queue_merges() {
    let w = world().await;
    w.until_green().await;
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.pr_number), (state::GREEN, Some(101)));
    assert!(w.fake.with(|f| f.enqueued.is_empty()));

    // green -> queued: one entry for the one pull request, from the story branch.
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::QUEUED);
    assert!(s.queue_entry_id.is_some());
    assert_eq!(
        w.fake.with(|f| f.enqueued.clone()),
        [(101, "story/3/writer".to_string())]
    );

    // queued -> shipped: the merge commit, the pull request number and `shipped_at` are what the
    // scheduler's `built` check reads (SYS-41).
    assert_eq!(w.tick().await, Outcome::Stopped);
    let s = w.story().await;
    assert_eq!(s.state, state::SHIPPED);
    assert_eq!(
        (s.merge_sha.as_deref(), s.pr_number),
        (Some("mergesha"), Some(101))
    );
    assert!(w.shipped_at().await);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 1);
    assert_eq!(w.tick().await, Outcome::Stopped);
    w.db.drop().await;
}

#[tokio::test]
async fn sys36_a_queued_story_waits_while_the_queue_checks() {
    let w = world().await;
    w.until_green().await;
    w.fake.with(|f| {
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Checking,
            detail: String::new(),
        })
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.story().await.state, state::QUEUED);
    assert!(!w.shipped_at().await);
    w.db.drop().await;
}

#[tokio::test]
async fn sys40_a_conflict_runs_resolve_once_and_the_pull_request_is_queued_again() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.resolve_script(&[(CODE_FILE, &["def write(rows): ...", "def head(): ..."])]);
    assert_eq!(w.drive().await, Outcome::Stopped);

    let s = w.story().await;
    assert_eq!(s.state, state::SHIPPED);
    assert_eq!(s.resolves, 1);
    // Queued, failed, Resolve, queued again, merged.
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 2);
    let runs = w.runs();
    let r = runs.last().unwrap();
    assert_eq!(r.step, Step::Resolve);
    assert_eq!(r.story_id.as_deref(), Some("writer"));
    assert_eq!(r.base_branch, "story/3/writer");
    assert_eq!(r.merge_branch.as_deref(), Some("main"));
    assert_eq!(
        r.handoff.as_deref(),
        Some("docs/features/3/handoffs/writer-resolve.md")
    );
    assert!(r.prompt.contains("`Resolve") || r.prompt.contains("Resolve step of story `writer`"));
    // The agent gets the queue's text, this story's spec and the files of the pull request.
    assert!(r.prompt.contains("conflict with main") && r.prompt.contains("Write rows as CSV."));
    assert!(!r.prompt.contains("This is a rerun"));
    // SYS-32: the description is rebuilt with the Resolve handoff.
    w.fake.with(|f| {
        let (pr, body) = f
            .pr_edits
            .last()
            .expect("the brief is edited after Resolve");
        assert_eq!(*pr, 101);
        assert!(
            body.contains("## Handoff `docs/features/3/handoffs/writer-resolve.md`"),
            "{body}"
        );
        assert!(body.contains("## Handoff `docs/features/3/handoffs/writer-test.md`"));
        assert!(body.contains("Step resolve"));
    });
    let names: Vec<&str> = r.context_pack.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "00-story.md",
            "10-shipped-stories.md",
            "20-failure.txt",
            "30-pr-files.md"
        ]
    );
    // Pushed on top of the branch, never forced.
    w.fake.with(|f| {
        assert_eq!(f.pushes.last().map(|p| p.2), Some(false));
        assert_eq!(
            f.pushes.last().map(|p| p.0.as_str()),
            Some("story/3/writer")
        );
    });
    w.db.drop().await;
}

/// SYS-39, SYS-40: the merge commit's files are its diff against `main`, so they hold the
/// story's Test and Build handoffs too. Those are the story's own output, not files outside its
/// paths (live 2026-12-24: demo #30 story label-helper was rejected for them).
#[tokio::test]
async fn sys40_resolve_does_not_count_the_story_handoffs_as_files_outside_its_paths() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.resolve_script(&[
        (CODE_FILE, &["def write(rows): ...", "def head(): ..."]),
        (
            "docs/features/3/handoffs/writer-test.md",
            &["## What was done"],
        ),
        (
            "docs/features/3/handoffs/writer-build.md",
            &["## What was done"],
        ),
    ]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    let s = w.story().await;
    assert_eq!(s.state, state::SHIPPED, "{:?}", s.detail);
    assert_eq!(s.resolves, 1);
    w.db.drop().await;
}

/// SYS-40: red CI after the queue's own merge of `main` is not a conflict, and gets Resolve too.
#[tokio::test]
async fn sys40_red_ci_after_the_queue_merged_main_in_runs_resolve_with_the_failing_output() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("checks failed: test");
    w.resolve_script(&[(CODE_FILE, &["fixed = 1"])]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    let r = runs.last().unwrap();
    assert_eq!(r.step, Step::Resolve);
    assert!(r.prompt.contains("checks failed: test"));
    assert_eq!(w.story().await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys40_a_second_queue_failure_raises_an_exception_and_retry_runs_resolve_again() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.queue_fails("checks failed: test");
    w.resolve_script(&[(CODE_FILE, &["a = 1"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(s.resume_state.as_deref(), Some(state::QUEUED));
    assert!(s.detail.contains("checks failed: test"));
    let items = w.design.of_kind("exception");
    assert_eq!(items.len(), 1);
    // Only one Resolve ran; nothing runs while the owner has not answered.
    assert_eq!(
        w.runs().iter().filter(|r| r.step == Step::Resolve).count(),
        1
    );
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(
        w.runs().iter().filter(|r| r.step == Step::Resolve).count(),
        1
    );
    w.design.with(|d| {
        let item = &d.items[0];
        assert!(item.2.contains("Merge queue failed after Resolve"));
        assert_eq!(item.4, ["retry", "drop"]);
    });

    // Retry with a note: a fresh round, Resolve runs again with the text and the note.
    w.design
        .answer(items[0], "retry", Some("keep the header row"));
    w.resolve_script(&[(CODE_FILE, &["b = 2"])]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    let r = runs.last().unwrap();
    assert_eq!(r.step, Step::Resolve);
    assert!(r.prompt.contains("keep the header row") && r.prompt.contains("checks failed: test"));
    assert!(r.prompt.contains("This is a rerun"));
    assert_eq!(w.story().await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys40_drop_answers_leave_the_story_dropped() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.queue_fails("conflict with main");
    w.resolve_script(&[(CODE_FILE, &["a = 1"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let items = w.design.of_kind("exception");
    w.design.answer(items[0], "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.story().await.state, state::DROPPED);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 2);
    // The owner's drop closes the pull request and deletes the branch.
    assert_eq!(
        w.design.with(|d| d.closed_prs.clone()),
        [(101, "Dropped by the owner.".to_string())]
    );
    assert_eq!(
        w.design.with(|d| d.deleted_branches.clone()),
        ["story/3/writer".to_string()]
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys40_sys39_a_resolve_that_leaves_markers_or_touches_other_files_is_rerun_then_an_exception()
 {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.resolve_script(&[(
        CODE_FILE,
        &["<<<<<<< HEAD", "x", "=======", "y", ">>>>>>> main"],
    )]);
    w.resolve_script(&[(CODE_FILE, &["ok = 1"]), ("src/other.py", &["x = 1"])]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert_eq!(s.resume_state.as_deref(), Some(state::QUEUED));
    assert!(s.detail.contains("src/other.py"), "{}", s.detail);
    // The rerun carried the first rejection as new input.
    let runs = w.runs();
    let resolves: Vec<&StepRequest> = runs.iter().filter(|r| r.step == Step::Resolve).collect();
    assert_eq!(resolves.len(), 2);
    assert!(resolves[1].prompt.contains("Conflict markers"));
    assert!(resolves[1].prompt.contains("This is a rerun"));
    // The rejected merges were not pushed, and the pull request was not queued again.
    assert_eq!(w.fake.with(|f| f.pushes.len()), 2);
    assert_eq!(w.fake.with(|f| f.enqueued.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys40_a_failed_resolve_run_is_rerun_once_then_an_exception() {
    let w = world().await;
    w.until_green().await;
    w.queue_fails("conflict with main");
    w.fake.with(|f| {
        f.resolve
            .push_back(StepScript::failed(FailReason::AgentError, "crashed"));
        f.resolve
            .push_back(StepScript::failed(FailReason::AgentError, "crashed again"));
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("crashed again"));
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.db.drop().await;
}

/// The two-story case of the demo: the second story's pull request conflicts once the first has
/// shipped; Resolve fixes it and the second ships as well.
#[tokio::test]
async fn sys40_two_stories_the_second_conflicts_after_the_first_ships_and_resolve_fixes_it() {
    let w = world().await;
    // A second story, `second`, starting at once like the first.
    let more = vec![Story {
        n: Some(2),
        builds: vec![],
        id: "second".into(),
        title: "CSV header".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), "tests/test_header.py".into()],
        spec: "Write a header row.".into(),
        changes_tests: vec![],
    }];
    load_stories(&w.db.pool, w.feature_id, &more).await.unwrap();
    sqlx::query("update stories set state = 'ready' where feature_id = $1 and story_id = 'second'")
        .bind(w.feature_id)
        .execute(&w.db.pool)
        .await
        .unwrap();

    // `writer` goes first and ships.
    w.until_green().await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.story().await.state, state::SHIPPED);

    // `second` is built after it; its pull request conflicts with what `writer` merged.
    w.test_script_for(
        "second",
        &[(
            "tests/test_header.py",
            &["def test_header():", "    assert False"],
        )],
    );
    w.build_script_for(
        "second",
        &[("src/export/header.py", &["def header(): ..."])],
    );
    w.ci(vec![
        ci_red(vec![failed_test("tests.test_header", "test_header")]),
        ci_green(),
    ]);
    w.queue_fails("conflict with main");
    w.fake.with(|f| {
        f.resolve.push_back(StepScript::ok(vec![merge_commit(
            "Merge main into story/3/second",
            &[(
                "src/export/header.py",
                &["def header(): ...", "# merged with csv.py"],
            )],
            "main0",
        )]))
    });
    for _ in 0..30 {
        if w.lane.tick(w.feature_id, "second").await.unwrap() != Outcome::Advanced {
            break;
        }
    }
    let second = get(&w.db.pool, w.feature_id, "second")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.state, state::SHIPPED);
    assert_eq!((second.resolves, second.pr_number), (1, Some(102)));
    assert!(second.merge_sha.is_some());

    let runs = w.runs();
    let steps: Vec<(Step, &str)> = runs
        .iter()
        .map(|r| (r.step, r.story_id.as_deref().unwrap()))
        .collect();
    assert_eq!(
        steps,
        [
            (Step::Test, "writer"),
            (Step::Build, "writer"),
            (Step::Test, "second"),
            (Step::Build, "second"),
            (Step::Resolve, "second")
        ]
    );
    // Resolve sees the spec of the story that shipped as well as its own.
    let r = runs.last().unwrap();
    assert!(r.prompt.contains("Write a header row."));
    assert!(r.prompt.contains("Write rows as CSV."));
    let shipped_pack = &r
        .context_pack
        .iter()
        .find(|(n, _)| n == "10-shipped-stories.md")
        .unwrap()
        .1;
    assert!(shipped_pack.contains("Write rows as CSV.") && !shipped_pack.contains("header row"));
    // Both pull requests went through the queue; the second twice.
    assert_eq!(
        w.fake.with(|f| f.enqueued.clone()),
        [
            (101, "story/3/writer".to_string()),
            (102, "story/3/second".to_string()),
            (102, "story/3/second".to_string())
        ]
    );
    w.db.drop().await;
}

#[test]
fn the_test_prompt_forbids_tests_that_pin_interim_behaviour() {
    let p = b42_bug::playbook::section(b42_feature::story::TEST, "prompt").unwrap();
    assert!(
        p.contains("do not write a test that pins behaviour a later story changes"),
        "{p}"
    );
}

const SATISFIED_JSON: &str =
    r#"{"verdict":"satisfied","tests":["tests/test_export.py::test_writes_rows"]}"#;
const EXISTING_TESTS: &str = "def test_writes_rows():\n    assert True\n";

impl World {
    /// A Test run that commits nothing and says the behaviour is already on main.
    fn satisfied_script(&self, verdict: &str, files: &[(&str, &str)]) {
        let mut all = vec![(".b42/test.json", verdict)];
        all.extend_from_slice(files);
        self.fake.with(|f| {
            f.test
                .push_back(StepScript::ok(vec![]).with_work_files(&all))
        });
    }
}

#[tokio::test]
async fn story_satisfied_a_verdict_naming_existing_tests_ends_the_story_without_a_pr() {
    let w = world().await;
    w.satisfied_script(SATISFIED_JSON, &[(TEST_FILE, EXISTING_TESTS)]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::SATISFIED);
    assert!(s.branch.is_none() && s.pr_number.is_none() && s.red_sha.is_none());
    assert_eq!(
        s.detail,
        "already on main: covered by tests/test_export.py::test_writes_rows"
    );
    let (handoff,): (Option<String>,) =
        sqlx::query_as("select handoff from stories where feature_id = $1 and story_id = $2")
            .bind(w.feature_id)
            .bind(&s.story_id)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert!(handoff.unwrap().contains("## State"));
    assert_eq!(w.fake.with(|f| f.pushes.len()), 0, "no branch pushed");
    // Terminal: the next tick does nothing.
    assert_eq!(w.tick().await, Outcome::Stopped);
    assert_eq!(w.story().await.state, state::SATISFIED);
    w.db.drop().await;
}

#[tokio::test]
async fn story_satisfied_a_verdict_naming_a_missing_test_is_rejected_with_the_reason() {
    let w = world().await;
    // The file is there, the function is not; then a second run names a missing file.
    w.satisfied_script(
        SATISFIED_JSON,
        &[(TEST_FILE, "def test_other():\n    pass\n")],
    );
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.retries), (state::READY, 1));
    let input = s.input.unwrap();
    assert!(
        input.contains("do not exist in the clone") && input.contains("test_writes_rows"),
        "{input}"
    );
    w.satisfied_script(SATISFIED_JSON, &[]);
    w.tick().await;
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION, "second rejection raises");
    w.db.drop().await;
}

#[tokio::test]
async fn story_satisfied_check_rejects_other_verdicts_empty_lists_and_paths_outside_the_clone() {
    let dir = std::env::temp_dir().join(format!("b42-satisfied-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::write(
        dir.join("tests/test_a.py"),
        "class T:\n    def test_x(self):\n        pass\n",
    )
    .unwrap();
    let ok = r#"{"verdict":"satisfied","tests":["tests/test_a.py::T::test_x[p1]"]}"#;
    assert!(check_satisfied(&dir, ok).is_ok());
    for bad in [
        r#"{"verdict":"red","tests":["tests/test_a.py::test_x"]}"#,
        r#"{"verdict":"satisfied","tests":[]}"#,
        r#"{"verdict":"satisfied","tests":["../x.py::test_x"]}"#,
        r#"{"verdict":"satisfied","tests":["tests/test_a.py::test"]}"#,
        "not json",
    ] {
        assert!(check_satisfied(&dir, bad).is_err(), "{bad}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

const OLD_FILE: &str = "tests/test_render.py";
const OLD_TESTS: &str =
    "def test_empty():\n    assert True\n\ndef test_other():\n    assert True\n";

/// `writer` changes `test_empty`, which is on the default branch in `tests/test_render.py`.
async fn changing_world() -> World {
    let w = world().await;
    sqlx::query(
        "update stories set changes_tests = array['tests/test_render.py::test_empty'], \
         paths = paths || 'tests/test_render.py'::text where feature_id = $1",
    )
    .bind(w.feature_id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.fake.with(|f| {
        f.main_files.insert(OLD_FILE.into(), OLD_TESTS.into());
    });
    w
}

impl World {
    /// A Test run that adds `test_writes_rows` and edits `tests/test_render.py`, which is
    /// `after` in the clone afterwards.
    fn changing_test(&self, after: &str) {
        let c = commit(
            "Test 3/writer: CSV writer",
            &[
                (TEST_FILE, &["def test_writes_rows():", "    assert False"]),
                (OLD_FILE, &["    assert render() == 'header'"]),
            ],
        );
        self.fake.with(|f| {
            f.test.push_back(StepScript {
                work_files: vec![(OLD_FILE.into(), after.into())],
                ..StepScript::ok(vec![c])
            })
        });
    }
}

fn red_with_named() -> CiStatus {
    ci_red(vec![
        failed_test("tests.test_export", "test_writes_rows"),
        failed_test("tests.test_render", "test_empty"),
    ])
}

#[tokio::test]
async fn a_named_changed_test_is_part_of_the_red_proof() {
    let w = changing_world().await;
    w.changing_test(OLD_TESTS);
    w.good_build();
    w.ci(vec![red_with_named(), ci_green()]);
    w.hold_queue();
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::QUEUED, "{}", s.detail);
    assert_eq!(
        s.test_ids,
        [
            format!("{TEST_FILE}::test_writes_rows"),
            format!("{OLD_FILE}::test_empty")
        ]
    );
    assert!(w.runs()[0].prompt.contains("test_render.py::test_empty"));
    w.db.drop().await;
}

/// The reason the second Test run of a rejected first one got.
async fn rejection(w: &World) -> String {
    w.tick().await;
    if w.story().await.state == state::TESTING {
        w.tick().await;
    }
    let s = w.story().await;
    assert_eq!((s.state.as_str(), s.retries), (state::READY, 1));
    s.input.unwrap()
}

#[tokio::test]
async fn a_named_test_that_still_passes_rejects_the_test_commit() {
    let w = changing_world().await;
    w.changing_test(OLD_TESTS);
    w.ci(vec![red_ok()]);
    let e = rejection(&w).await;
    assert!(
        e.contains("do not: tests/test_render.py::test_empty"),
        "{e}"
    );
    w.db.drop().await;
}

/// `changing_world` where `TEST_FILE` is on the default branch too and the Test commit
/// removes `removed` from `file`.
async fn removing_world(file: &str) -> World {
    let w = changing_world().await;
    w.fake.with(|f| {
        f.main_files.insert(TEST_FILE.into(), OLD_TESTS.into());
    });
    w.changing_test(OLD_TESTS);
    w.fake.with(|f| {
        let c = &mut f.test[0].commits[0];
        c.removed
            .insert(file.into(), vec!["    assert True".into()]);
    });
    w
}

#[tokio::test]
async fn removing_a_line_of_an_existing_test_file_without_a_named_test_rejects_the_test_commit() {
    let w = removing_world(TEST_FILE).await;
    let e = rejection(&w).await;
    assert!(
        e.contains("hold no test the story plan names: tests/test_export.py"),
        "{e}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn adding_lines_to_an_unnamed_file_and_changing_a_named_one_are_accepted() {
    // `TEST_FILE` only gets added lines; a line of the named test's file is changed.
    let w = removing_world(OLD_FILE).await;
    w.good_build();
    w.ci(vec![red_with_named(), ci_green()]);
    w.hold_queue();
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::QUEUED, "{}", s.detail);
    w.db.drop().await;
}

#[tokio::test]
async fn deleting_or_renaming_a_named_test_rejects_the_test_commit() {
    let w = changing_world().await;
    w.changing_test("def test_empty_renamed():\n    assert False\n");
    // The head's report no longer has `test_empty`.
    w.fake.with(|f| {
        f.reports.insert(
            "sha1".into(),
            Report::Cases(vec![TestCase {
                outcome: TestOutcome::Failed,
                ..passing("tests.test_export", "test_writes_rows")
            }]),
        )
    });
    w.ci(vec![red_ok()]);
    let e = rejection(&w).await;
    assert!(
        e.contains("deletes or renames") && e.contains("test_render.py::test_empty"),
        "{e}"
    );
    w.db.drop().await;
}

#[test]
fn sys61_a_named_test_behind_a_symlink_out_of_the_clone_is_not_read() {
    let out = tempfile_dir("outside");
    let clone = tempfile_dir("clone");
    std::fs::write(out.join("test_x.py"), "def test_marker(): pass\n").unwrap();
    std::os::unix::fs::symlink(out.join("test_x.py"), clone.join("test_x.py")).unwrap();
    std::os::unix::fs::symlink(&out, clone.join("tests")).unwrap();
    for file in ["test_x.py", "tests/test_x.py"] {
        let verdict = format!(r#"{{"verdict":"satisfied","tests":["{file}::test_marker"]}}"#);
        let res = b42_feature::story::check_satisfied(&clone, &verdict);
        assert!(res.is_err(), "{file}: {res:?}");
    }
}

fn tempfile_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("b42-sys61-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn sys62_a_story_sent_back_builds_again_with_the_note_and_a_drop_drops_it() {
    let w = world().await;
    w.until_green().await;
    let outcome = |state, detail: &str| QueueEntryState {
        state,
        detail: detail.into(),
    };
    w.fake.with(|f| {
        f.queue_outcomes.extend([
            outcome(QueueState::SentBack, "keep the workflow"),
            outcome(QueueState::Dropped, ""),
        ])
    });
    w.good_build();
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.story().await.state, state::DROPPED);
    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    assert_eq!(runs[2].step, Step::Build);
    assert!(runs[2].prompt.contains("keep the workflow"));
    assert!(w.design.of_kind("exception").is_empty());
    assert_eq!(
        w.design.with(|d| d.deleted_branches.clone()),
        ["story/3/writer".to_string()]
    );
    w.db.drop().await;
}

// SYS-68: stubs.

const STUB_FILE: &str = "src/export/csv.rs";
const STUB: &[&str] = &["pub fn write(rows: &[u8]) -> Vec<u8> {", "    todo!()", "}"];

/// A world whose repository allows stubs; the story branch holds `STUB` in `STUB_FILE`, the
/// default branch an empty file.
async fn stub_world() -> World {
    let w = world().await;
    w.fake.with(|f| {
        f.config = Some("stubs = \"todo!()\"\n".into());
        f.files.insert(STUB_FILE.into(), STUB.join("\n"));
        f.main_files.insert(STUB_FILE.into(), String::new());
    });
    w
}

impl World {
    /// A Test run that adds a test and the stub; its handoff names `listed`.
    fn stub_test(&self, stub: &[&str], listed: &str) {
        let handoff = format!(
            "## State\nstubs: {listed}\n## Assumptions\nnone\n## Owner answers\nnone\n## Next\nn\n"
        );
        self.fake.with(|f| {
            f.test.push_back(
                StepScript::ok(vec![commit(
                    "Test 3/writer: CSV writer",
                    &[(TEST_FILE, &["def test_writes_rows():"]), (STUB_FILE, stub)],
                )])
                .with_handoff(&handoff),
            )
        });
    }

    /// A Build run that removes `removed` from the stub file and adds `added`.
    fn filling_build(&self, removed: &[&str], added: &[&str]) {
        let mut c = commit("Build 3/writer: CSV writer", &[(STUB_FILE, added)]);
        c.removed.insert(
            STUB_FILE.into(),
            removed.iter().map(|l| (*l).to_owned()).collect(),
        );
        self.fake
            .with(|f| f.build.push_back(StepScript::ok(vec![c])));
    }
}

#[tokio::test]
async fn sys68_a_story_adds_a_stub_and_build_replaces_it() {
    let w = stub_world().await;
    w.stub_test(STUB, STUB_FILE);
    w.filling_build(&["    todo!()"], &["    rows.to_vec()"]);
    w.ci(vec![red_ok(), ci_green()]);
    w.hold_queue();
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story().await;
    assert_eq!(s.state, state::QUEUED);
    assert_eq!(s.test_files, [TEST_FILE, STUB_FILE]);
    let runs = w.runs();
    assert!(
        runs[0]
            .prompt
            .contains("Stubs: this repository allows them")
    );
    assert!(
        runs[1]
            .prompt
            .contains(&format!("added empty stubs in: {STUB_FILE}."))
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys68_a_test_commit_with_a_body_or_an_unlisted_stub_is_rejected() {
    let w = stub_world().await;
    w.stub_test(&["pub fn write() -> u8 {", "    1", "}"], STUB_FILE);
    w.stub_test(STUB, "none");
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.unwrap().contains("adds `1`"));
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("does not list the stubs"), "{}", s.detail);
    assert_eq!(w.fake.with(|f| f.pushes.len()), 0);
    w.db.drop().await;
}

#[tokio::test]
async fn sys68_a_build_that_leaves_a_stub_is_rejected() {
    let w = stub_world().await;
    w.stub_test(STUB, STUB_FILE);
    w.build_script(&[("src/export/other.rs", &["fn other() {}"])]);
    w.filling_build(&["    todo!()"], &["    todo!(\"later\")"]);
    w.ci(vec![red_ok()]);
    for _ in 0..4 {
        w.tick().await;
    }
    let s = w.story().await;
    assert_eq!(s.state, state::EXCEPTION, "{}", s.detail);
    assert!(s.detail.contains(STUB_FILE), "{}", s.detail);
    assert_eq!(w.fake.with(|f| f.pushes.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys68_a_red_commit_without_a_report_asks_for_a_stub() {
    let w = stub_world().await;
    w.stub_test(STUB, STUB_FILE);
    w.ci(vec![ci_red(vec![])]);
    w.tick().await;
    w.tick().await;
    let s = w.story().await;
    assert_eq!(s.state, state::READY);
    let input = s.input.unwrap();
    assert!(
        input.contains("does not compile leaves no report"),
        "{input}"
    );
    assert!(input.contains("add an empty stub"), "{input}");
    w.db.drop().await;
}
