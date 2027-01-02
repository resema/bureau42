//! SYS-141, SYS-142, SYS-143, SYS-145 in the story lane and the scheduler: a story with a
//! question for the owner is held while the other stories go on (arc42 06 "A step asks, the
//! owner answers", "Where the gate is", "A held story"; feature #201, demo scenario 6).

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{
    Fake, StepScript, ci_green, ci_red, commit, failed_test, merge_commit, passing,
};
use b42_bug::ports::{QueueEntryState, QueueState, RepoRef, Step, StepRequest};
use b42_bug::question;
use b42_feature::Outcome;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox};
use b42_feature::sched::Scheduler;
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane, StoryRow, get, state};
use common::TestDb;
use std::sync::{Arc, Mutex};

const NOTE: &str = "Keep them.";

/// The feature's Inbox, which also remembers the items it was asked to show a toast for.
struct Toasts {
    inner: Arc<FakeDesign>,
    shown: Mutex<Vec<i64>>,
}

#[async_trait]
impl FeatureInbox for Toasts {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        self.inner.raise(kind, subject, title, body, options).await
    }

    async fn answer(&self, item: i64) -> Result<Option<Answer>> {
        FeatureInbox::answer(self.inner.as_ref(), item).await
    }

    async fn toast(&self, item: i64) -> Result<()> {
        self.shown.lock().unwrap().push(item);
        Ok(())
    }
}

/// A question as the database has it, with its item.
#[derive(Debug, sqlx::FromRow)]
struct Asked {
    item: i64,
    kind: String,
    subject: String,
    story_id: Option<String>,
    step: String,
    branch: Option<String>,
    path: String,
    question: String,
    settled: bool,
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    inbox: Arc<Toasts>,
    lane: Arc<StoryLane>,
    sched: Scheduler,
    repo: i64,
    feature: i64,
}

fn test_file(id: &str) -> String {
    format!("tests/test_{id}.py")
}

fn handoff_file(id: &str, step: &str) -> String {
    format!("docs/features/3/handoffs/{id}-{step}.md")
}

/// A handoff whose `## Next` asks `questions`.
fn asking(questions: &[&str]) -> String {
    let next: String = questions
        .iter()
        .map(|q| format!("- QUESTION: {q}\n"))
        .collect();
    format!(
        "# Handoff\n\n## State\ndone\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n\
         ## Next\n{next}"
    )
}

/// A feature with `stories` (id, after), all `waiting` as Cut leaves them.
async fn world(stories: &[(&str, &[&str])]) -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.files
            .insert("docs/features/3/feature.md".into(), "# Export\n".into());
    });
    let design = Arc::new(FakeDesign::default());
    let inbox = Arc::new(Toasts {
        inner: design.clone(),
        shown: Mutex::default(),
    });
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
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
    let plan: Vec<Story> = stories
        .iter()
        .map(|(id, after)| Story {
            n: None,
            builds: vec![],
            id: (*id).into(),
            title: format!("Story {id}"),
            after: after.iter().map(|a| (*a).into()).collect(),
            paths: vec![format!("src/{id}/**"), test_file(id)],
            spec: format!("Do {id}."),
            changes_tests: vec![],
        })
        .collect();
    load_stories(&db.pool, feature, &plan).await.unwrap();
    fake.with(|s| {
        s.main_suite = vec![passing("tests.test_old", "test_was_green")];
    });
    let lane = Arc::new(StoryLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: inbox.clone(),
            host: design.clone(),
        },
    ));
    let sched = Scheduler::new(
        db.pool.clone(),
        fake.clone(),
        design.clone(),
        lane.clone(),
        2.0,
    );
    World {
        db,
        fake,
        inbox,
        lane,
        sched,
        repo,
        feature,
    }
}

/// One `ready` story, `writer`, for the tests that tick the lane alone.
async fn lane_world() -> World {
    let w = world(&[("writer", &[])]).await;
    w.make_ready("writer").await;
    w
}

fn red(id: &str) -> b42_bug::ports::CiStatus {
    ci_red(vec![failed_test(
        &format!("tests.test_{id}"),
        &format!("test_{id}"),
    )])
}

fn test_commit(id: &str) -> StepScript {
    let file = test_file(id);
    let test = format!("def test_{id}():");
    StepScript::ok(vec![commit(
        &format!("Test 3/{id}"),
        &[(file.as_str(), &[test.as_str(), "    assert False"])],
    )])
}

fn build_commit(id: &str) -> StepScript {
    let file = format!("src/{id}/code.py");
    StepScript::ok(vec![commit(
        &format!("Build 3/{id}"),
        &[(file.as_str(), &["x = 1"])],
    )])
}

fn satisfied_run(handoff: &str) -> StepScript {
    StepScript::ok(vec![])
        .with_work_files(&[
            ("tests/test_old.py", "def test_was_green():\n    pass\n"),
            (
                ".b42/test.json",
                r#"{"verdict":"satisfied","tests":["tests/test_old.py::test_was_green"]}"#,
            ),
        ])
        .with_handoff(handoff)
}

/// Whether the run's context pack holds `text`.
fn packs(run: &StepRequest, text: &str) -> bool {
    run.context_pack.iter().any(|(_, c)| c.contains(text))
}

impl World {
    async fn make_ready(&self, id: &str) {
        sqlx::query("update stories set state = 'ready' where feature_id = $1 and story_id = $2")
            .bind(self.feature)
            .bind(id)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn story(&self, id: &str) -> StoryRow {
        get(&self.db.pool, self.feature, id).await.unwrap().unwrap()
    }

    async fn stored_handoff(&self, id: &str) -> String {
        sqlx::query_scalar("select handoff from stories where feature_id = $1 and story_id = $2")
            .bind(self.feature)
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    async fn tick(&self) -> Outcome {
        self.lane.tick(self.feature, "writer").await.unwrap()
    }

    /// Tick `writer` until the lane stops advancing.
    async fn drive(&self) -> Outcome {
        for _ in 0..20 {
            let o = self.tick().await;
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("story does not come to rest");
    }

    /// `n` scheduler passes, each with all it started.
    async fn passes(&self, n: usize) {
        for _ in 0..n {
            self.sched.run_repo(self.repo).await.unwrap();
            self.sched.idle().await;
        }
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    fn runs_of(&self, step: Step, id: &str) -> Vec<StepRequest> {
        self.runs()
            .into_iter()
            .filter(|r| r.step == step && r.story_id.as_deref() == Some(id))
            .collect()
    }

    /// Script a run of `step` of story `id`, whatever the order of the runs.
    fn script(&self, step: Step, id: &str, script: StepScript) {
        self.fake.with(|f| {
            f.story_scripts
                .entry((step.as_str().to_owned(), id.to_owned()))
                .or_default()
                .push_back(script)
        });
    }

    /// CI results of the next pushes to the branch of story `id`.
    fn ci_of(&self, id: &str, results: Vec<b42_bug::ports::CiStatus>) {
        self.fake.with(|f| {
            f.ci_for_branches
                .entry(format!("story/3/{id}"))
                .or_default()
                .extend(results)
        });
    }

    /// The next queue entry stays in line.
    fn hold_queue(&self) {
        self.fake.with(|f| {
            f.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::Queued,
                detail: String::new(),
            })
        });
    }

    fn file(&self, path: &str) -> String {
        self.fake.with(|f| f.files[path].clone())
    }

    /// The commits that wrote answers into a branch.
    fn answer_commits(&self) -> usize {
        self.fake.with(|f| {
            f.branch_commits
                .iter()
                .filter(|c| c.message.starts_with("Owner answers:"))
                .count()
        })
    }

    fn enqueued(&self) -> usize {
        self.fake.with(|f| f.enqueued.len())
    }

    async fn asked(&self) -> Vec<Asked> {
        sqlx::query_as(
            "select q.inbox_item_id as item, i.kind, i.subject, q.story_id, q.step, q.branch, \
             q.path, q.question, q.settled_at is not null as settled \
             from questions q join inbox_items i on i.id = q.inbox_item_id \
             order by q.inbox_item_id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn answer(&self, item: i64) {
        b42_inbox::store::answer(&self.db.pool, item, "answer", Some(NOTE))
            .await
            .unwrap();
    }

    /// The one question asked so far.
    async fn only_question(&self) -> Asked {
        let mut asked = self.asked().await;
        assert_eq!(asked.len(), 1, "{asked:?}");
        asked.remove(0)
    }

    /// `asked` is the question `question` of `step` of story `id`, with a toast.
    fn assert_asked(&self, asked: &Asked, id: &str, step: &str, question: &str) {
        assert_eq!(asked.kind, "question");
        assert_eq!(asked.subject, format!("feature #3 story {id}"));
        assert_eq!(asked.story_id.as_deref(), Some(id));
        assert_eq!(asked.step, step);
        assert_eq!(asked.path, handoff_file(id, step));
        assert_eq!(asked.question, question);
        let toasts = self.inbox.shown.lock().unwrap().clone();
        assert_eq!(
            toasts.iter().filter(|i| **i == asked.item).count(),
            1,
            "one toast for item {}: {toasts:?}",
            asked.item
        );
    }
}

#[tokio::test]
async fn sys141_an_accepted_test_handoff_raises_its_question_and_a_rejected_one_none() {
    let w = lane_world().await;
    // The first run leaves the story's paths, so it is rejected.
    w.fake.with(|f| {
        f.test.push_back(
            StepScript::ok(vec![commit("Test 3/writer", &[("src/other.py", &["x"])])])
                .with_handoff(&asking(&["Asked by a rejected run?"])),
        );
        f.test
            .push_back(test_commit("writer").with_handoff(&asking(&["Keep or drop the rows?"])));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert!(w.asked().await.is_empty());
    assert_eq!(w.tick().await, Outcome::Advanced);

    let q = w.only_question().await;
    w.assert_asked(&q, "writer", "test", "Keep or drop the rows?");
    assert_eq!(q.branch.as_deref(), Some("story/3/writer"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_build_waits_for_every_answer_while_ci_does_not_and_gets_them_in_its_pack() {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test.push_back(
            test_commit("writer")
                .with_handoff(&asking(&["Keep or drop the rows?", "Comma or tab?"])),
        );
        f.build.push_back(build_commit("writer"));
        f.ci_for_pushes.extend([red("writer"), ci_green()]);
    });
    w.hold_queue();

    // The red proof is not gated; Build is.
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.story("writer").await.state, state::BUILDING);
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs().len(), 1, "no Build run");

    let asked = w.asked().await;
    assert_eq!(asked.len(), 2, "{asked:?}");
    w.answer(asked[0].item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.runs().len(), 1, "one of two answered: still held");
    assert_eq!(w.answer_commits(), 0);

    w.answer(asked[1].item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.answer_commits(), 1);
    assert!(w.file(&handoff_file("writer", "test")).contains(NOTE));
    let builds = w.runs_of(Step::Build, "writer");
    assert_eq!(builds.len(), 1);
    assert!(packs(&builds[0], NOTE), "{:?}", builds[0].context_pack);
    assert!(packs(&builds[0], "Comma or tab?"));
    assert_eq!(w.story("writer").await.state, state::QUEUED);
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_rerun_of_test_waits_and_gets_the_story_and_feature_answers() {
    let w = lane_world().await;
    // A settled question of the feature itself.
    let mut tx = w.db.pool.begin().await.unwrap();
    let feature_item = question::record(
        &mut tx,
        &question::Work::Feature(w.feature),
        Step::Design,
        None,
        "docs/features/3/handoffs/design.md",
        &asking(&["One file or two?"]),
    )
    .await
    .unwrap()[0];
    tx.commit().await.unwrap();
    b42_inbox::store::answer(&w.db.pool, feature_item, "answer", Some("One file only."))
        .await
        .unwrap();
    let repo = RepoRef {
        id: w.repo,
        name: "demo".into(),
        github: "resema/bureau42-demo".into(),
        default_branch: "main".into(),
    };
    question::gate(
        &w.db.pool,
        w.fake.as_ref(),
        &repo,
        &question::Work::Feature(w.feature),
    )
    .await
    .unwrap();

    w.fake.with(|f| {
        f.test
            .push_back(test_commit("writer").with_handoff(&asking(&["Keep or drop the rows?"])));
        f.test.push_back(test_commit("writer"));
        // CI is green on the first Test commit, so it is rejected and Test runs again.
        f.ci_for_pushes.extend([ci_green()]);
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.story("writer").await.state, state::READY);
    assert_eq!(w.runs().len(), 1, "no second Test run while held");

    let asked = w.asked().await;
    let item = asked.iter().find(|q| q.story_id.is_some()).unwrap().item;
    w.answer(item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    let tests = w.runs_of(Step::Test, "writer");
    assert_eq!(tests.len(), 2);
    assert!(packs(&tests[1], NOTE), "{:?}", tests[1].context_pack);
    assert!(
        packs(&tests[1], "One file only."),
        "{:?}",
        tests[1].context_pack
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_build_question_holds_queueing_until_answered_and_the_description_follows() {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test.push_back(test_commit("writer"));
        f.build
            .push_back(build_commit("writer").with_handoff(&asking(&["Ship it as it is?"])));
        f.ci_for_pushes.extend([red("writer"), ci_green()]);
    });
    w.hold_queue();

    // CI of the Build commit is not gated; queueing is.
    assert_eq!(w.drive().await, Outcome::Waiting);
    let s = w.story("writer").await;
    assert_eq!(s.state, state::GREEN);
    assert!(s.pr_number.is_some());
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.enqueued(), 0);
    let q = w.only_question().await;
    w.assert_asked(&q, "writer", "build", "Ship it as it is?");
    assert_eq!(q.branch.as_deref(), Some("story/3/writer"));

    w.answer(q.item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.enqueued(), 1);
    assert_eq!(w.answer_commits(), 1);
    assert!(w.file(&handoff_file("writer", "build")).contains(NOTE));
    assert!(w.stored_handoff("writer").await.contains(NOTE));
    let edits = w.fake.with(|f| f.pr_edits.clone());
    assert!(
        edits.last().is_some_and(|(_, body)| body.contains(NOTE)),
        "the description is rebuilt: {edits:?}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys141_a_resolve_handoff_raises_its_question_and_holds_queueing() {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test.push_back(test_commit("writer"));
        f.build.push_back(build_commit("writer"));
        f.ci_for_pushes.extend([red("writer"), ci_green()]);
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "conflict".into(),
        });
        f.resolve.push_back(
            StepScript::ok(vec![merge_commit(
                "Merge main into story/3/writer",
                &[("src/writer/code.py", &["x = 2"])],
                "main0",
            )])
            .with_handoff(&asking(&["Which side wins?"])),
        );
    });
    w.hold_queue();

    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.runs_of(Step::Resolve, "writer").len(), 1);
    assert_eq!(w.enqueued(), 1, "not queued again while held");
    let q = w.only_question().await;
    w.assert_asked(&q, "writer", "resolve", "Which side wins?");
    assert_eq!(q.branch.as_deref(), Some("story/3/writer"));

    w.answer(q.item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.enqueued(), 2);
    assert!(w.file(&handoff_file("writer", "resolve")).contains(NOTE));
    w.db.drop().await;
}

#[tokio::test]
async fn bug393_a_resolve_answer_sends_the_story_back_to_test_on_its_branch() {
    assert_resolve_send_back(
        Step::Test,
        "TEST CHANGE: tests/test_writer.py:2: may this go back to Test, then Build?",
        "Yes, go back to Test. Change line 2 to assert x == 3, then update Build to set x = 3.",
        StepScript::ok(vec![commit(
            "Adjust writer test",
            &[("tests/test_writer.py", &["    assert x == 3"])],
        )]),
    )
    .await;
}

#[tokio::test]
async fn bug393_a_resolve_answer_sends_the_story_back_to_build() {
    assert_resolve_send_back(
        Step::Build,
        "May this go back to Build to correct the writer?",
        "Yes, go back to Build and set x = 3.",
        StepScript::ok(vec![commit(
            "Adjust writer",
            &[("src/writer/code.py", &["x = 3"])],
        )]),
    )
    .await;
}

async fn assert_resolve_send_back(step: Step, question: &str, answer: &str, script: StepScript) {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test.push_back(test_commit("writer"));
        f.build.push_back(build_commit("writer"));
        f.ci_for_pushes.extend([red("writer"), ci_green()]);
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "conflict".into(),
        });
        f.resolve.push_back(
            StepScript::ok(vec![merge_commit(
                "Merge main into story/3/writer",
                &[("src/writer/code.py", &["x = 2"])],
                "main0",
            )])
            .with_handoff(&asking(&[question])),
        );
    });
    w.hold_queue();

    assert_eq!(w.drive().await, Outcome::Waiting);
    let q = w.only_question().await;
    w.assert_asked(&q, "writer", "resolve", question);
    let before = w.runs().len();
    assert_eq!(w.enqueued(), 1);
    let pushes_before = w.fake.with(|f| f.pushes.len());

    w.script(step, "writer", script);
    b42_inbox::store::answer(&w.db.pool, q.item, "answer", Some(answer))
        .await
        .unwrap();
    for _ in 0..20 {
        let outcome = w.tick().await;
        if w.runs().len() > before || w.enqueued() > 1 || outcome != Outcome::Advanced {
            break;
        }
    }

    let runs = w.runs();
    let enqueued = w.enqueued();
    let force_pushed = w
        .fake
        .with(|f| f.pushes[pushes_before..].iter().any(|(_, _, force)| *force));
    w.db.drop().await;

    assert_eq!(
        runs.get(before).map(|run| run.step),
        Some(step),
        "expected a run after the Resolve answer; queue submissions: {enqueued}"
    );
    assert_eq!(enqueued, 1, "run the approved step before requeueing");
    let run = &runs[before];
    assert_eq!(run.base_branch, "story/3/writer");
    assert!(!force_pushed, "the story branch must keep its history");
    assert!(packs(run, answer) || run.prompt.contains(answer));
}

#[tokio::test]
async fn sys142_resolve_waits_for_an_open_question_and_gets_the_answer() {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test.push_back(test_commit("writer"));
        f.build.push_back(build_commit("writer"));
        f.ci_for_pushes.extend([red("writer"), ci_green()]);
        f.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "conflict".into(),
        });
        f.resolve.push_back(StepScript::ok(vec![merge_commit(
            "Merge main into story/3/writer",
            &[("src/writer/code.py", &["x = 2"])],
            "main0",
        )]));
    });
    w.hold_queue();
    for _ in 0..10 {
        if w.enqueued() == 1 {
            break;
        }
        w.tick().await;
    }
    assert_eq!(w.enqueued(), 1);
    // A question that is open when Resolve is next.
    let mut tx = w.db.pool.begin().await.unwrap();
    let item = question::record(
        &mut tx,
        &question::Work::Story {
            feature: w.feature,
            story: "writer".into(),
        },
        Step::Build,
        Some("story/3/writer"),
        &handoff_file("writer", "build"),
        &asking(&["Ship it as it is?"]),
    )
    .await
    .unwrap()[0];
    tx.commit().await.unwrap();

    assert_eq!(w.drive().await, Outcome::Waiting);
    assert!(w.runs_of(Step::Resolve, "writer").is_empty());

    w.answer(item).await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    let resolves = w.runs_of(Step::Resolve, "writer");
    assert_eq!(resolves.len(), 1);
    assert!(packs(&resolves[0], NOTE), "{:?}", resolves[0].context_pack);
    w.db.drop().await;
}

#[tokio::test]
async fn sys141_a_satisfied_test_step_raises_its_question_without_a_branch() {
    let w = lane_world().await;
    w.fake.with(|f| {
        f.test
            .push_back(satisfied_run(&asking(&["Is the old test enough?"])))
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.story("writer").await.state, state::SATISFIED);
    let q = w.only_question().await;
    w.assert_asked(&q, "writer", "test", "Is the old test enough?");
    assert_eq!(q.branch, None);
    w.db.drop().await;
}

#[tokio::test]
async fn demo6_one_story_asks_the_other_builds_and_the_asking_one_has_no_build_run() {
    let w = world(&[("asks", &[]), ("goes", &[])]).await;
    w.script(
        Step::Test,
        "asks",
        test_commit("asks").with_handoff(&asking(&["Keep or drop the rows?"])),
    );
    w.script(Step::Build, "asks", build_commit("asks"));
    w.script(Step::Test, "goes", test_commit("goes"));
    w.script(Step::Build, "goes", build_commit("goes"));
    w.ci_of("asks", vec![red("asks"), ci_green()]);
    w.ci_of("goes", vec![red("goes"), ci_green()]);
    w.hold_queue();

    w.passes(4).await;
    assert_eq!(w.runs_of(Step::Build, "goes").len(), 1);
    assert!(w.runs_of(Step::Build, "asks").is_empty());
    assert_eq!(w.story("asks").await.state, state::BUILDING);
    let q = w.only_question().await;
    w.assert_asked(&q, "asks", "test", "Keep or drop the rows?");

    // The scheduler takes the story up again once the owner has answered.
    w.answer(q.item).await;
    w.passes(3).await;
    let builds = w.runs_of(Step::Build, "asks");
    assert_eq!(builds.len(), 1);
    assert!(packs(&builds[0], NOTE), "{:?}", builds[0].context_pack);
    w.db.drop().await;
}

/// The cap is one: `asks` comes first, and `goes` must run its Test while `asks` is held.
async fn assert_goes_gets_the_slot(w: &World, state_of_asks: &str) {
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    w.script(Step::Test, "goes", test_commit("goes"));
    w.passes(4).await;
    let q = w.only_question().await;
    assert_eq!(q.story_id.as_deref(), Some("asks"));
    assert!(!q.settled);
    assert_eq!(w.story("asks").await.state, state_of_asks);
    assert_eq!(
        w.runs_of(Step::Test, "goes").len(),
        1,
        "the held story takes no place of the cap"
    );
}

#[tokio::test]
async fn sys142_a_held_story_waiting_for_test_ci_frees_its_slot() {
    let w = world(&[("asks", &[]), ("goes", &[])]).await;
    w.script(
        Step::Test,
        "asks",
        test_commit("asks").with_handoff(&asking(&["Keep or drop the rows?"])),
    );
    // CI of `asks` stays pending.
    assert_goes_gets_the_slot(&w, state::TESTING).await;
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_held_story_waiting_for_build_ci_frees_its_slot() {
    let w = world(&[("asks", &[]), ("goes", &[])]).await;
    w.script(Step::Test, "asks", test_commit("asks"));
    w.script(
        Step::Build,
        "asks",
        build_commit("asks").with_handoff(&asking(&["Ship it as it is?"])),
    );
    // The Build commit's CI stays pending.
    w.ci_of("asks", vec![red("asks")]);
    assert_goes_gets_the_slot(&w, state::BUILDING).await;
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_held_ready_story_gets_no_run_and_frees_its_slot() {
    let w = world(&[("asks", &[]), ("goes", &[])]).await;
    w.script(
        Step::Test,
        "asks",
        test_commit("asks").with_handoff(&asking(&["Keep or drop the rows?"])),
    );
    w.script(Step::Test, "asks", test_commit("asks"));
    // Rejected, so Test is next again.
    w.ci_of("asks", vec![ci_green()]);
    assert_goes_gets_the_slot(&w, state::READY).await;
    assert_eq!(w.runs_of(Step::Test, "asks").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_story_held_before_build_gets_no_run_and_frees_its_slot() {
    let w = world(&[("asks", &[]), ("goes", &[])]).await;
    w.script(
        Step::Test,
        "asks",
        test_commit("asks").with_handoff(&asking(&["Keep or drop the rows?"])),
    );
    w.script(Step::Build, "asks", build_commit("asks"));
    w.ci_of("asks", vec![red("asks")]);
    assert_goes_gets_the_slot(&w, state::BUILDING).await;
    assert!(w.runs_of(Step::Build, "asks").is_empty());
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_satisfied_story_blocks_its_successors_until_answered() {
    let w = world(&[("first", &[]), ("next", &["first"])]).await;
    w.make_ready("first").await;
    w.fake.with(|f| {
        f.test
            .push_back(satisfied_run(&asking(&["Is the old test enough?"])))
    });
    w.lane.tick(w.feature, "first").await.unwrap();
    assert_eq!(w.story("first").await.state, state::SATISFIED);
    w.script(Step::Test, "next", test_commit("next"));

    w.passes(3).await;
    assert_eq!(w.story("next").await.state, state::WAITING);
    assert!(w.runs_of(Step::Test, "next").is_empty());

    let q = w.only_question().await;
    w.answer(q.item).await;
    w.passes(3).await;
    let stored = w.stored_handoff("first").await;
    assert!(stored.contains(NOTE), "{stored}");
    assert!(w.only_question().await.settled);
    assert_eq!(w.answer_commits(), 0, "no branch: nothing to commit");
    assert_eq!(w.runs_of(Step::Test, "next").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys142_a_feature_with_an_unsettled_satisfied_story_is_not_built() {
    let w = world(&[("only", &[])]).await;
    w.make_ready("only").await;
    w.fake.with(|f| {
        f.main_ci = ci_green();
        f.test
            .push_back(satisfied_run(&asking(&["Is the old test enough?"])));
    });
    w.lane.tick(w.feature, "only").await.unwrap();

    w.passes(3).await;
    assert_eq!(w.feature_state().await, "building");

    let q = w.only_question().await;
    w.answer(q.item).await;
    w.passes(3).await;
    assert_eq!(w.feature_state().await, "built");
    let stored = w.stored_handoff("only").await;
    assert!(stored.contains(NOTE), "{stored}");
    w.db.drop().await;
}
