mod common;

use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test};
use b42_bug::ports::{CiStatus, FailReason, Step, StepRequest};
use b42_feature::Outcome;
use b42_feature::cut::{Slice, load_slices};
use b42_feature::fakes::FakeDesign;
use b42_feature::slice::{Ports, SliceLane, SliceRow, get, state};
use b42_feature::store;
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
    lane: SliceLane,
    feature_id: i64,
}

fn plan() -> Vec<Slice> {
    vec![Slice {
        id: "writer".into(),
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), TEST_FILE.into()],
        spec: "Write rows as CSV.".into(),
    }]
}

/// A feature that G2 has cut and merged, with one slice that B1 has made `ready`. The repo has a
/// `never:` path inside the slice's paths.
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
    load_slices(&db.pool, feature_id, &plan()).await.unwrap();
    sqlx::query("update slices set state = 'ready' where feature_id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.config = Some("never = [\"src/export/secret/**\"]\n".into());
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });
    let lane = SliceLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            inbox: design.clone(),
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
    async fn slice(&self) -> SliceRow {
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
        panic!("slice does not come to rest");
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

    fn good_test(&self) {
        self.test_script(&[(TEST_FILE, &["def test_writes_rows():", "    assert False"])]);
    }

    fn good_build(&self) {
        self.build_script(&[(CODE_FILE, &["def write(rows): ..."])]);
    }
}

fn red_ok() -> CiStatus {
    ci_red(vec![failed_test("tests.test_export", "test_writes_rows")])
}

#[tokio::test]
async fn sys35_sys36_a_slice_goes_red_then_green_and_opens_one_pr() {
    let w = world().await;
    w.good_test();
    w.good_build();
    w.ci(vec![red_ok(), ci_green()]);
    assert_eq!(w.drive().await, Outcome::Stopped);

    let s = w.slice().await;
    assert_eq!(s.state, state::GREEN);
    assert_eq!(s.branch.as_deref(), Some("slice/3/writer"));
    assert_eq!(s.pr_number, Some(101));
    assert_eq!(s.test_ids, [format!("{TEST_FILE}::test_writes_rows")]);
    assert_eq!(s.failing_tests, [format!("{TEST_FILE}::test_writes_rows")]);
    assert!(s.red_ci_url.is_some() && s.green_ci_url.is_some());

    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].step, runs[1].step), (Step::Test, Step::Build));
    assert_eq!(runs[0].slice_id.as_deref(), Some("writer"));
    assert_eq!(runs[0].bug_id, w.feature_id);
    // Test starts from the default branch, Build from the slice branch (SYS-36).
    assert_eq!(runs[0].base_branch, "main");
    assert_eq!(runs[1].base_branch, "slice/3/writer");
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
            [("slice/3/writer", true), ("slice/3/writer", false)]
        );
        assert_eq!(f.prs.len(), 1);
        let (title, body) = &f.prs[0];
        assert_eq!(title, "Slice 3/writer: CSV writer");
        assert!(body.contains("Red proof:") && body.contains("Green proof:"));
        // The brief holds this slice's two handoffs and no other.
        assert!(
            body.contains("## Handoff `docs/features/3/handoffs/writer-test.md`"),
            "{body}"
        );
        assert!(
            body.contains("## Handoff `docs/features/3/handoffs/writer-build.md`"),
            "{body}"
        );
        // TODO(B3): queueing; B2 leaves the PR out of the queue.
        assert!(f.enqueued.is_empty());
    });
    // A green slice is left alone until B3 queues it.
    assert_eq!(w.tick().await, Outcome::Stopped);
    assert_eq!(w.fake.with(|f| f.prs.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_test_commit_touching_non_test_files_is_rejected_then_rerun_with_the_reason() {
    let w = world().await;
    // Inside the slice's paths, but not a test path.
    w.test_script(&[
        (TEST_FILE, &["def test_writes_rows():"]),
        (CODE_FILE, &["x = 1"]),
    ]);
    w.good_test();
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.slice().await;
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
    let s = w.slice().await;
    assert_eq!((s.state.as_str(), s.retries), (state::TESTING, 1));
    // The count goes back to 0 only when the red proof holds.
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_test_commit_without_a_test_is_rejected() {
    let w = world().await;
    w.test_script(&[(TEST_FILE, &["x = 1"])]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.slice().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("adds no test"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_ci_red_on_other_tests_than_the_added_ones_is_rejected() {
    let w = world().await;
    w.good_test();
    w.good_test();
    w.ci(vec![
        ci_red(vec![
            failed_test("tests.test_export", "test_writes_rows"),
            failed_test("tests.test_old", "test_was_green"),
        ]),
        ci_red(vec![failed_test("tests.test_old", "test_was_green")]),
    ]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    // Second rejection: the exception (no further rerun).
    let s = w.slice().await;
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
    let s = w.slice().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("do not fail"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_a_build_commit_changing_a_test_file_is_rejected_then_rerun() {
    let w = world().await;
    w.good_test();
    // Inside the slice's paths, and the Test step's own file.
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
    let s = w.slice().await;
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
    assert_eq!(w.slice().await.state, state::GREEN);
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
    let s = w.slice().await;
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
    assert_eq!(w.slice().await.state, state::GREEN);
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_file_outside_the_slice_paths_is_rerun_once_then_an_exception() {
    let w = world().await;
    w.good_test();
    w.build_script(&[("src/other.py", &["x = 1"])]);
    w.build_script(&[(CODE_FILE, &["ok = 1"]), ("README.md", &["x"])]);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.slice().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("outside the slice's paths") && s.detail.contains("README.md"));
    // The first violation went back as new input of the rerun.
    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    assert!(runs[2].prompt.contains("outside the slice's paths"));
    assert!(runs[2].prompt.contains("src/other.py"));
    assert_eq!(w.fake.with(|f| f.prs.len()), 0);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    // The Inbox text says what happened and what each option does.
    w.design.with(|d| {
        let item = &d.items[0];
        assert!(item.1.contains("slice writer") && item.2.contains("slice paths violated"));
        assert_eq!(item.4, ["retry", "drop"]);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_test_commit_outside_the_slice_paths_is_rejected() {
    let w = world().await;
    // A test path, but not one of this slice's paths: it belongs to a sibling slice.
    w.test_script(&[("tests/test_other.py", &["def test_other():"])]);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let s = w.slice().await;
    assert_eq!(s.state, state::READY);
    assert!(s.input.as_deref().unwrap().contains("tests/test_other.py"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys39_a_never_path_is_rejected_and_dropping_the_exception_drops_the_slice() {
    let w = world().await;
    w.good_test();
    let never = [("src/export/secret/key.py", &["x = 1"][..])];
    w.build_script(&never);
    w.build_script(&never);
    w.ci(vec![red_ok()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.slice().await;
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
    assert_eq!(w.slice().await.state, state::DROPPED);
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
    let s = w.slice().await;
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
    let s = w.slice().await;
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
    // The rerun builds on the slice branch, which already holds the first Build.
    assert_eq!(runs[2].base_branch, "slice/3/writer");
    assert_eq!(w.slice().await.state, state::GREEN);
    w.db.drop().await;
}

#[tokio::test]
async fn sys35_pending_ci_waits_and_times_out_into_an_exception() {
    let db_world = world().await;
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let lane = SliceLane::new(
        db_world.db.pool.clone(),
        Ports {
            code: db_world.fake.clone(),
            runner: db_world.fake.clone(),
            inbox: db_world.design.clone(),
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
    let s = db_world.slice().await;
    assert_eq!(s.state, state::EXCEPTION);
    assert!(s.detail.contains("timed out waiting for CI"));
    db_world.db.drop().await;
}

/// B1's scheduler holds the lane as a `SliceStepper`: the adapter must behave as `tick`.
#[tokio::test]
async fn wiring_a_ready_slice_advances_to_testing_through_the_stepper() {
    use b42_feature::sched::SliceStepper;
    let w = world().await;
    w.good_test();
    w.ci(vec![red_ok()]);
    let stepper: Arc<dyn SliceStepper> = Arc::new(SliceLane::new(
        w.db.pool.clone(),
        Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            inbox: w.design.clone(),
        },
    ));
    assert!(stepper.enabled());
    assert_eq!(
        stepper.tick(w.feature_id, "writer").await.unwrap(),
        Outcome::Advanced
    );
    assert_eq!(w.slice().await.state, state::TESTING);
    w.db.drop().await;
}

#[tokio::test]
async fn wiring_a_failing_slice_goes_to_exception_with_its_own_inbox_item() {
    use b42_feature::sched::SliceStepper;
    let w = world().await;
    w.good_test();
    let never = [("src/export/secret/key.py", &["x = 1"][..])];
    w.build_script(&never);
    w.build_script(&never);
    w.ci(vec![red_ok()]);
    let stepper: Arc<dyn SliceStepper> = Arc::new(SliceLane::new(
        w.db.pool.clone(),
        Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            inbox: w.design.clone(),
        },
    ));
    for _ in 0..20 {
        if stepper.tick(w.feature_id, "writer").await.unwrap() != Outcome::Advanced {
            break;
        }
    }
    assert_eq!(w.slice().await.state, state::EXCEPTION);
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.db.drop().await;
}
