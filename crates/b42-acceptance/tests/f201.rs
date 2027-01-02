//! Acceptance tests of feature #201: a question in a step handoff reaches the owner as an Inbox
//! item. One test per scenario of the demo. The daemon's loops run over a schema of their own,
//! with the lanes' in-memory forge, code host, runner and queue, and the database Inbox the
//! daemon uses; the owner acts through the built `b42`.

mod common;

use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test, passing};
use b42_bug::ports::{Issue, StepRequest, StepResult, StepRunner};
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::Scheduler;
use b42_feature::story::StoryLane;
use b42_testdb::{TestSchema, seed_usage_reading};
use b42_wire::daemon::BugLoop;
use b42_wire::inbox::DbInbox;
use common::b42;
use serde_json::Value;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

/// No toast leaves a test.
struct Silent;

impl b42_inbox::Notifier for Silent {
    fn notify(&self, _title: &str, _body: &str) {}
}

/// The fake runner, keeping the Reproduce handoff as the branch has it when a Fix run starts.
struct Runner {
    fake: Arc<Fake>,
    handoff_at_fix: Mutex<Option<String>>,
}

#[async_trait]
impl StepRunner for Runner {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        if req.step.as_str() == "fix" {
            let text = self.fake.with(|s| s.files.get(REPRODUCE_HANDOFF).cloned());
            *self.handoff_at_fix.lock().unwrap() = text;
        }
        self.fake.run(req).await
    }
}

/// A migrated database with one repository, and what stands around the daemon.
struct World {
    db: TestSchema,
    home: tempfile::TempDir,
    pool: PgPool,
    repo: i64,
    fake: Arc<Fake>,
    runner: Arc<Runner>,
    inbox: Arc<DbInbox>,
}

impl World {
    async fn new() -> World {
        let db = TestSchema::create("f201").await;
        let pool = b42_store::connect(&db.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        seed_usage_reading(&pool, 1.0).await;
        let repo: i64 = sqlx::query_scalar(
            "insert into repos (name, github) values ('demo', 'owner/demo') returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let fake = Arc::new(Fake::default());
        fake.with(|s| {
            s.main_suite = vec![passing("tests.test_old", "test_old")];
            s.files
                .insert("docs/features/5/feature.md".into(), "# Export\n".into());
        });
        let runner = Arc::new(Runner {
            fake: fake.clone(),
            handoff_at_fix: Mutex::new(None),
        });
        let inbox = Arc::new(DbInbox::new(pool.clone(), Arc::new(Silent)));
        World {
            db,
            home: tempfile::tempdir().unwrap(),
            pool,
            repo,
            fake,
            runner,
            inbox,
        }
    }

    /// The output of `b42 <args>`, which must succeed.
    fn cli(&self, args: &[&str]) -> String {
        let out = b42(args, &self.db.url, self.home.path());
        assert!(out.status.success(), "b42 {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// The open items, as `b42 inbox list --json` shows them.
    fn items(&self) -> Vec<Value> {
        serde_json::from_str(&self.cli(&["inbox", "list", "--json"])).unwrap()
    }

    fn items_of(&self, kind: &str) -> Vec<Value> {
        let mut items = self.items();
        items.retain(|i| i["kind"] == kind);
        items
    }

    /// The runs of `step` (of `story`, when one is named) that have started.
    fn runs(&self, step: &str, story: Option<&str>) -> usize {
        self.fake.with(|s| {
            s.runs
                .iter()
                .filter(|r| r.step.as_str() == step)
                .filter(|r| story.is_none() || r.story_id.as_deref() == story)
                .count()
        })
    }
}

// --- A bug ---

const REPRODUCE_HANDOFF: &str = "docs/bugs/7/handoffs/reproduce.md";

/// A handoff with the four sections and `next` under `## Next`.
fn handoff(next: &str) -> String {
    format!(
        "# Handoff\n\n## State\n\nDone.\n\n## Assumptions\n\nnone\n\n## Owner answers\n\n\
         none\n\n## Next\n\n{next}\n"
    )
}

/// Bug #7 is open, its Reproduce run leaves a test that CI shows red and a handoff with `next`
/// under `## Next`, and its Fix run is ready to be made. Returns the daemon's bug loop.
fn bug(w: &World, next: &str) -> BugLoop {
    w.fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "Rows are lost".into(),
            body: "The export loses rows.".into(),
        });
        s.reproduce.push_back(
            StepScript::ok(vec![commit(
                "Reproduce #7: rows are lost",
                &[("tests/test_rows.py", &["def test_rows(): assert False"])],
            )])
            .with_handoff(&handoff(next)),
        );
        s.ci_for_pushes
            .push_back(ci_red(vec![failed_test("tests.test_rows", "test_rows")]));
        s.fix.push_back(StepScript::ok(vec![commit(
            "Fix #7: keep the rows",
            &[("src/rows.py", &["KEEP = True"])],
        )]));
    });
    let ports = b42_bug::Ports {
        forge: w.fake.clone(),
        code: w.fake.clone(),
        runner: w.runner.clone(),
        queue: w.fake.clone(),
        inbox: w.inbox.clone(),
    };
    BugLoop::new(w.pool.clone(), b42_bug::Lane::new(w.pool.clone(), ports))
}

/// Passes of the daemon's bug loop, each to its end.
async fn passes(daemon: &BugLoop, n: usize) {
    for _ in 0..n {
        for task in daemon.pass().await.unwrap() {
            task.await.unwrap();
        }
    }
}

/// The state of the only bug, and whether its red proof is recorded.
async fn bug_state(w: &World) -> (String, bool) {
    sqlx::query_as("select state, red_ci_url is not null from bugs")
        .fetch_one(&w.pool)
        .await
        .unwrap()
}

const ONE_QUESTION: &str = "- QUESTION: Keep or drop the rows?";

/// Scenario: a question reaches the Inbox
#[tokio::test]
async fn a_question_reaches_the_inbox() {
    // Given a bug whose Reproduce handoff asks `QUESTION: Keep or drop the rows?`
    let w = World::new().await;
    let daemon = bug(&w, ONE_QUESTION);
    // When the daemon accepts the Reproduce step
    passes(&daemon, 1).await;
    assert_eq!(w.runs("reproduce", None), 1);
    // Then `b42 inbox list` shows one item with `Keep or drop the rows?`
    let list = w.cli(&["inbox", "list"]);
    assert_eq!(list.lines().count(), 1, "{list}");
    assert!(list.contains("Keep or drop the rows?"), "{list}");
}

/// Scenario: the next step waits
#[tokio::test]
async fn the_next_step_waits() {
    // Given that bug with its red proof holding and the question unanswered
    let w = World::new().await;
    let daemon = bug(&w, ONE_QUESTION);
    passes(&daemon, 1).await;
    assert_eq!(bug_state(&w).await, ("red".to_string(), true));
    assert_eq!(w.items_of("question").len(), 1);
    // When the daemon makes several passes
    passes(&daemon, 5).await;
    // Then no Fix run starts
    assert_eq!(w.runs("fix", None), 0);
}

/// Scenario: the answer reaches the next step
#[tokio::test]
async fn the_answer_reaches_the_next_step() {
    // Given that bug waiting on its question
    let w = World::new().await;
    let daemon = bug(&w, ONE_QUESTION);
    passes(&daemon, 2).await;
    assert_eq!(w.runs("fix", None), 0);
    let items = w.items_of("question");
    assert_eq!(items.len(), 1, "{items:?}");
    let id = items[0]["id"].to_string();
    // When the owner runs `b42 inbox answer <id> answer --note "Keep them."`
    w.cli(&["inbox", "answer", &id, "answer", "--note", "Keep them."]);
    passes(&daemon, 2).await;
    // Then Fix starts, and its Reproduce handoff has `Keep them.` under `## Owner answers`
    assert_eq!(w.runs("fix", None), 1);
    let text = w.runner.handoff_at_fix.lock().unwrap().clone();
    let text = text.expect("a Reproduce handoff when Fix starts");
    let (_, after) = text.split_once("## Owner answers").expect("the section");
    let (answers, _) = after.split_once("\n## Next").expect("the next section");
    assert!(answers.contains("Keep them."), "{text}");
}

/// Scenario: two questions
#[tokio::test]
async fn two_questions() {
    // Given a handoff with two `QUESTION:` items
    let w = World::new().await;
    let daemon = bug(
        &w,
        "- QUESTION: Keep or drop the rows?\n- QUESTION: Warn the user too?",
    );
    passes(&daemon, 1).await;
    let items = w.items_of("question");
    assert_eq!(items.len(), 2, "{items:?}");
    // When the owner answers only one of them
    let id = items[0]["id"].to_string();
    w.cli(&["inbox", "answer", &id, "answer", "--note", "Keep them."]);
    passes(&daemon, 5).await;
    // Then the next step still does not start
    assert_eq!(bug_state(&w).await, ("red".to_string(), true));
    assert_eq!(w.items_of("question").len(), 1);
    assert_eq!(w.runs("fix", None), 0);
}

/// Scenario: no question
#[tokio::test]
async fn no_question() {
    // Given a handoff whose `## Next` has notes and no `QUESTION:` item
    let w = World::new().await;
    let daemon = bug(
        &w,
        "- The rows are kept in memory.\n- Is the export also affected? Not checked.",
    );
    // When the step is accepted
    passes(&daemon, 1).await;
    assert_eq!(w.runs("reproduce", None), 1);
    // Then no `question` item is raised and the next step starts
    let all = w.cli(&["inbox", "list", "--all", "--json"]);
    let all: Vec<Value> = serde_json::from_str(&all).unwrap();
    assert!(all.iter().all(|i| i["kind"] != "question"), "{all:?}");
    assert_eq!(w.runs("fix", None), 1);
}

// --- A feature ---

/// Feature #5 in the database; returns its row id.
async fn feature(w: &World) -> i64 {
    b42_feature::store::insert_new(&w.pool, w.repo, 5, "Export", "Export the rows.")
        .await
        .unwrap();
    sqlx::query_scalar("select id from features")
        .fetch_one(&w.pool)
        .await
        .unwrap()
}

/// Scenario: Shape asks nothing
#[tokio::test]
async fn shape_asks_nothing() {
    // Given a feature whose Shape handoff has a `QUESTION:` item
    let w = World::new().await;
    let id = feature(&w).await;
    let md = [
        "# Export",
        "",
        "Serves: StR-1",
        "",
        "## Acceptance demo",
        "",
        "- Given a list",
        "- When I export it",
        "- Then I get a CSV",
    ];
    w.fake.with(|s| {
        s.files.insert(
            "docs/requirements/stakeholder.md".into(),
            "# Stakeholder requirements\n\n### StR-1 Export\n".into(),
        );
        s.files
            .insert("docs/features/5/feature.md".into(), md.join("\n"));
        s.shape.push_back(
            StepScript::ok(vec![commit(
                "Shape #5",
                &[("docs/features/5/feature.md", &md)],
            )])
            .with_handoff(&handoff("- QUESTION: CSV or JSON?")),
        );
    });
    let lane = b42_feature::FeatureLane::new(
        w.pool.clone(),
        b42_feature::Ports {
            forge: w.fake.clone(),
            code: w.fake.clone(),
            runner: w.runner.clone(),
            inbox: w.inbox.clone(),
            host: Arc::new(FakeDesign::default()),
            queue: w.fake.clone(),
        },
    );
    // When Shape and Check succeed
    for _ in 0..8 {
        if lane.tick(id).await.unwrap() != b42_feature::Outcome::Advanced {
            break;
        }
    }
    assert_eq!(w.runs("shape", None), 1);
    assert_eq!(w.runs("check", None), 1);
    // Then the Inbox has the `intent` item and no `question` item
    let items = w.items();
    assert_eq!(w.items_of("intent").len(), 1, "{items:?}");
    assert_eq!(w.items_of("question").len(), 0, "{items:?}");
}

/// Scenario: one story asks
#[tokio::test]
async fn one_story_asks() {
    // Given two independent stories, and the Test handoff of one asks a question
    let w = World::new().await;
    let id = feature(&w).await;
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(id)
        .execute(&w.pool)
        .await
        .unwrap();
    let plan = ["a", "b"]
        .map(|s| {
            format!(
                "[[story]]\nid = \"{s}\"\ntitle = \"Story {s}\"\n\
                 paths = [\"src/{s}.py\", \"tests/test_{s}.py\"]\nspec = \"Do {s}.\"\n"
            )
        })
        .join("\n");
    let plan = b42_feature::cut::parse_plan(&plan).unwrap();
    b42_feature::cut::load_stories(&w.pool, id, &plan)
        .await
        .unwrap();
    w.fake.with(|s| {
        for (story, next) in [("a", "- QUESTION: Keep or drop the rows?"), ("b", "none")] {
            let test = format!("tests/test_{story}.py");
            let src = format!("src/{story}.py");
            s.story_scripts.insert(
                ("test".into(), story.into()),
                [StepScript::ok(vec![commit(
                    &format!("Test {story}"),
                    &[(test.as_str(), &["def test_it(): assert False"])],
                )])
                .with_handoff(&handoff(next))]
                .into(),
            );
            s.story_scripts.insert(
                ("build".into(), story.into()),
                [StepScript::ok(vec![commit(
                    &format!("Build {story}"),
                    &[(src.as_str(), &["DONE = True"])],
                )])]
                .into(),
            );
            s.ci_for_branches.insert(
                format!("story/5/{story}"),
                [
                    ci_red(vec![failed_test(&format!("tests.test_{story}"), "test_it")]),
                    ci_green(),
                ]
                .into(),
            );
        }
    });
    let stories = StoryLane::new(
        w.pool.clone(),
        b42_feature::story::Ports {
            code: w.fake.clone(),
            runner: w.runner.clone(),
            queue: w.fake.clone(),
            inbox: w.inbox.clone(),
            host: Arc::new(FakeDesign::default()),
        },
    );
    let daemon = Scheduler::new(
        w.pool.clone(),
        w.fake.clone(),
        w.inbox.clone(),
        Arc::new(stories),
        b42_store::usage::DEFAULT_WINDOW_PU,
    );
    // When the daemon makes several passes
    for _ in 0..6 {
        daemon.run_repo(w.repo).await.unwrap();
        daemon.idle().await;
    }
    // Then the other story builds, and the asking one has no Build run
    assert_eq!(w.runs("test", Some("a")), 1);
    let items = w.items_of("question");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(w.runs("build", Some("b")), 1);
    assert_eq!(w.runs("build", Some("a")), 0);
}
