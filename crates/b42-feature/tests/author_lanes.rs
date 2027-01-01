//! Who answered (F179, arc42 08 "Who answered"): the story and Accept lanes pass
//! bureau42's notes on as unconfirmed, and rerun on them.

mod common;

use b42_bug::fakes::merge_commit;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test, passing};
use b42_bug::ports::{
    FailReason, QueueEntryState, QueueState, Step, StepRequest, TestCase, TestOutcome,
};
use b42_feature::Outcome;
use b42_feature::accept::{self, AcceptLane};
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::store;
use b42_feature::story::{self, StoryLane, StoryRow, state};
use b42_inbox::{Author, author_words};
use common::TestDb;
use std::sync::Arc;

const TEST_FILE: &str = "tests/test_export.py";
const CODE_FILE: &str = "src/export/csv.py";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    feature_id: i64,
}

/// Feature #3 in `feature_state`, with its acceptance demo on the default branch.
async fn world(feature_state: &str) -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo_id, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature_id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = $2 where id = $1")
        .bind(feature_id)
        .bind(feature_state)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.main_suite = vec![passing("tests.test_old", "test_was_green")];
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });
    World {
        db,
        fake,
        design,
        feature_id,
    }
}

/// A `planned` feature with one `ready` story, and its lane.
async fn story_world() -> (World, StoryLane) {
    let w = world("planned").await;
    let plan = [Story {
        n: None,
        builds: vec![],
        id: "writer".into(),
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), TEST_FILE.into()],
        spec: "Write rows as CSV.".into(),
        changes_tests: vec![],
    }];
    load_stories(&w.db.pool, w.feature_id, &plan).await.unwrap();
    sqlx::query("update stories set state = 'ready' where feature_id = $1")
        .bind(w.feature_id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let lane = StoryLane::new(
        w.db.pool.clone(),
        story::Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            queue: w.fake.clone(),
            inbox: w.design.clone(),
            host: w.design.clone(),
        },
    );
    (w, lane)
}

/// A `built` feature, and its Accept lane.
async fn accept_world() -> (World, AcceptLane) {
    let w = world("built").await;
    w.fake.with(|s| {
        s.ci_cases = Some(vec![TestCase {
            classname: "tests.acceptance.3.test_export".into(),
            name: "test_two_lines".into(),
            outcome: TestOutcome::Passed,
        }]);
        s.config = Some("test = \"uv run pytest\"\n".into());
    });
    let lane = AcceptLane::new(
        w.db.pool.clone(),
        accept::Ports {
            code: w.fake.clone(),
            runner: w.fake.clone(),
            queue: w.fake.clone(),
            inbox: w.design.clone(),
            host: w.design.clone(),
        },
        w.fake.clone(),
    );
    (w, lane)
}

impl World {
    async fn story(&self) -> StoryRow {
        story::get(&self.db.pool, self.feature_id, "writer")
            .await
            .unwrap()
            .unwrap()
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    /// One Test and one Build run that take the story to its pull request.
    fn good_scripts(&self) {
        self.fake.with(|f| {
            f.test.push_back(StepScript::ok(vec![commit(
                "Test 3/writer: CSV writer",
                &[(TEST_FILE, &["def test_writes_rows():", "    assert False"])],
            )]));
            f.build.push_back(StepScript::ok(vec![commit(
                "Build 3/writer: CSV writer",
                &[(CODE_FILE, &["def write(rows): ..."])],
            )]));
            f.ci_for_pushes.extend([
                ci_red(vec![failed_test("tests.test_export", "test_writes_rows")]),
                ci_green(),
            ]);
        });
    }

    fn queue_ends(&self, state: QueueState, detail: &str) {
        self.fake.with(|f| {
            f.queue_outcomes.push_back(QueueEntryState {
                state,
                detail: detail.into(),
            })
        });
    }
}

async fn drive_story(w: &World, lane: &StoryLane) -> Outcome {
    for _ in 0..30 {
        let o = lane.tick(w.feature_id, "writer").await.unwrap();
        if o != Outcome::Advanced {
            return o;
        }
    }
    panic!("story does not come to rest");
}

async fn drive_accept(w: &World, lane: &AcceptLane) -> Outcome {
    for _ in 0..30 {
        let o = lane.tick(w.feature_id).await.unwrap();
        if o != Outcome::Advanced {
            return o;
        }
    }
    panic!("accept does not come to rest");
}

fn words(decision: i64) -> String {
    author_words(Author::Bureau42 {
        decision,
        kept: false,
    })
}

/// The prompt and the whole pack of a run.
fn input_of(run: &StepRequest) -> (String, String) {
    let pack: Vec<&str> = run.context_pack.iter().map(|(_, c)| c.as_str()).collect();
    (run.prompt.clone(), pack.join("\n"))
}

#[tokio::test]
async fn f179_a_send_back_of_a_story_names_bureau42_in_the_build_rerun() {
    let note = "Quote every field.";
    let by_bureau42 = format!("{}: {note}", words(5));
    for (detail, says, never) in [
        (
            note.to_owned(),
            format!("The owner sent the pull request back: {note}"),
            words(5),
        ),
        (
            by_bureau42.clone(),
            by_bureau42,
            "The owner sent".to_owned(),
        ),
    ] {
        let (w, lane) = story_world().await;
        w.good_scripts();
        w.queue_ends(QueueState::SentBack, &detail);
        w.fake.with(|f| {
            f.build
                .push_back(StepScript::failed(FailReason::Budget, "over budget"))
        });
        assert_eq!(drive_story(&w, &lane).await, Outcome::Waiting);
        let runs = w.runs();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[2].step, Step::Build);
        let (prompt, pack) = input_of(&runs[2]);
        for text in [prompt, pack] {
            assert!(text.contains(&says), "{text}");
            assert!(!text.contains(&never), "{text}");
        }
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_bureau42s_retry_of_a_story_reruns_with_its_words_and_decision_number() {
    let (w, lane) = story_world().await;
    w.fake.with(|f| {
        for _ in 0..2 {
            f.test
                .push_back(StepScript::failed(FailReason::Budget, "over budget"));
        }
    });
    assert_eq!(drive_story(&w, &lane).await, Outcome::Waiting);
    let item = w.design.of_kind("exception")[0];
    w.design.answer_as_bureau42(item, "retry", None, 3);
    assert_eq!(drive_story(&w, &lane).await, Outcome::Waiting);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    let (prompt, _) = input_of(&runs[1]);
    assert!(prompt.contains(&words(3)), "{prompt}");
    assert!(!prompt.contains("Owner's note"), "{prompt}");
    w.db.drop().await;
}

#[tokio::test]
async fn f179_a_retried_resolve_with_a_note_is_a_rerun_for_both_authors() {
    // Only the `retry` section of playbooks/resolve.md says this.
    const RETRY_SECTION: &str = "Do not rewrite earlier commits";
    for bureau42 in [false, true] {
        let (w, lane) = story_world().await;
        w.good_scripts();
        w.queue_ends(QueueState::Failed, "conflict with main");
        w.queue_ends(QueueState::Failed, "conflict again");
        w.fake.with(|f| {
            for _ in 0..2 {
                f.resolve.push_back(StepScript::ok(vec![merge_commit(
                    "Merge main into story/3/writer",
                    &[(CODE_FILE, &["def write(rows): ..."])],
                    "main0",
                )]));
            }
        });
        assert_eq!(drive_story(&w, &lane).await, Outcome::Waiting);
        assert_eq!(w.story().await.state, state::EXCEPTION);
        let item = w.design.of_kind("exception")[0];
        if bureau42 {
            w.design
                .answer_as_bureau42(item, "retry", Some("keep both columns"), 6);
        } else {
            w.design.answer(item, "retry", Some("keep both columns"));
        }
        w.queue_ends(QueueState::Queued, "");
        assert_eq!(drive_story(&w, &lane).await, Outcome::Waiting);

        let runs: Vec<StepRequest> = w
            .runs()
            .into_iter()
            .filter(|r| r.step == Step::Resolve)
            .collect();
        assert_eq!(runs.len(), 2);
        assert!(!runs[0].prompt.contains(RETRY_SECTION));
        let prompt = &runs[1].prompt;
        assert!(prompt.contains(RETRY_SECTION), "{bureau42}: {prompt}");
        assert!(prompt.contains("keep both columns"), "{prompt}");
        assert_eq!(prompt.contains(&words(6)), bureau42, "{prompt}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_a_send_back_of_the_acceptance_tests_names_bureau42_in_the_accept_rerun() {
    let note = "Test the header row too.";
    let by_bureau42 = format!("{}: {note}", words(11));
    for (detail, says, never) in [
        (
            note.to_owned(),
            format!("The owner sent the pull request back: {note}"),
            words(11),
        ),
        (
            by_bureau42.clone(),
            by_bureau42,
            "The owner sent".to_owned(),
        ),
    ] {
        let (w, lane) = accept_world().await;
        w.fake.with(|f| {
            f.accept.push_back(StepScript::ok(vec![commit(
                "Accept 3: Export as CSV",
                &[(
                    "tests/acceptance/3/test_export.py",
                    &["def test_two_lines():", "    assert True"],
                )],
            )]));
            f.accept
                .push_back(StepScript::failed(FailReason::SameInput, "stop here"));
            f.ci_for_pushes.push_back(ci_green());
        });
        w.queue_ends(QueueState::SentBack, &detail);
        assert_eq!(drive_accept(&w, &lane).await, Outcome::Waiting);
        let runs = w.runs();
        assert_eq!(runs.len(), 2);
        let (prompt, _) = input_of(&runs[1]);
        assert!(prompt.contains(&says), "{prompt}");
        assert!(!prompt.contains(&never), "{prompt}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_bureau42s_retry_of_accept_reruns_with_its_words_and_decision_number() {
    let (w, lane) = accept_world().await;
    w.fake.with(|f| {
        for _ in 0..2 {
            f.accept
                .push_back(StepScript::failed(FailReason::SameInput, "same input"));
        }
    });
    assert_eq!(drive_accept(&w, &lane).await, Outcome::Waiting);
    let item = w.design.of_kind("exception")[0];
    w.design.answer_as_bureau42(item, "retry", None, 12);
    assert_eq!(drive_accept(&w, &lane).await, Outcome::Waiting);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    let (prompt, _) = input_of(&runs[1]);
    assert!(prompt.contains(&words(12)), "{prompt}");
    assert!(!prompt.contains("Owner's note"), "{prompt}");
    w.db.drop().await;
}
