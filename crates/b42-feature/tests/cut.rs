mod common;

use b42_auto::classify::{Case, Class, Classified, Thing, classify};
use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::{FailReason, QueueEntryState, QueueState, Step, StepRequest};
use b42_feature::cut::load_stories;
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;
const PLAN_PATH: &str = "docs/features/3/stories.toml";
const ADR: &str = "docs/arc42/09-decisions/ADR-0009-csv-export.md";
const ARC42: &str = "docs/arc42/05-building-blocks/export.md";

const PLAN: &str = "[[story]]\nid = \"writer\"\nn = 1\nbuilds = [\"SYS-5\"]\ntitle = \"CSV writer\"\nafter = []\n\
    paths = [\"src/export/**\"]\nspec = \"Write rows as CSV.\"\n\n\
    [[story]]\nid = \"cli\"\nn = 2\nbuilds = [\"SYS-5\"]\ntitle = \"Export command\"\nafter = [\"writer\"]\n\
    paths = [\"src/cli.py\", \"tests/test_export.py\"]\nspec = \"Add the command.\"\n";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: FeatureLane,
    id: i64,
}

/// A feature whose Design is done: state `designed`, design PR 101, with an
/// arc42 file but no ADR in the PR, and no `never:` path.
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
        "Users want a CSV, see SYS-5.",
    )
    .await
    .unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'designed', pr_number = 101 where id = $1")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.files.insert(
            "docs/requirements/system.md".into(),
            "# System\n\n### SYS-5 The list\n\nTHE SYSTEM SHALL list things.\n".into(),
        );
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
        s.files
            .insert(ARC42.into(), "## Export\nA CSV writer.\n".into());
        s.files.insert(PLAN_PATH.into(), PLAN.into());
        s.pr_files = vec![ARC42.into(), "docs/features/3/feature.md".into()];
        s.config = Some("never = [\"infra/**\"]\n".into());
    });
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            inbox: design.clone(),
            host: design.clone(),
            queue: fake.clone(),
        },
    );
    World {
        db,
        fake,
        design,
        lane,
        id,
    }
}

impl World {
    /// Tick until the feature is in `state` or comes to rest.
    async fn until(&self, state: State) -> Outcome {
        for _ in 0..30 {
            if self.feature().await.state().unwrap() == state {
                return Outcome::Advanced;
            }
            let o = self.lane.tick(self.id).await.unwrap();
            if o != Outcome::Advanced && self.feature().await.state().unwrap() != state {
                return o;
            }
        }
        panic!("feature does not come to rest");
    }

    async fn drive(&self) -> Outcome {
        for _ in 0..30 {
            let o = self.lane.tick(self.id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("feature does not come to rest");
    }

    async fn feature(&self) -> Feature {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    async fn state(&self) -> State {
        self.feature().await.state().unwrap()
    }

    fn script(&self, s: StepScript) {
        self.fake.with(|f| f.cut.push_back(s));
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| {
            f.runs
                .iter()
                .filter(|r| r.step != Step::Check)
                .cloned()
                .collect()
        })
    }

    async fn story_count(&self) -> i64 {
        sqlx::query_scalar("select count(*) from stories")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

fn pack_file(run: &StepRequest, name: &str) -> Option<String> {
    run.context_pack
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c.clone())
}

fn plan_commit(text: &str) -> StepScript {
    let lines: Vec<&str> = text.lines().collect();
    StepScript::ok(vec![commit(
        "Cut #3: Export as CSV",
        &[(PLAN_PATH, &lines)],
    )])
}

fn good() -> StepScript {
    plan_commit(PLAN)
}

#[tokio::test]
async fn sys22_cut_takes_designed_to_cut_on_the_same_pr() {
    let w = world().await;
    w.script(good());
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Cut);
    assert_eq!(f.pr_number, Some(101));
    assert_eq!((f.retries, f.input), (0, None));

    let runs = w.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].step, Step::Cut);
    assert_eq!(runs[0].base_branch, "feature/3");
    assert!(runs[0].prompt.contains("`Cut #3: Export as CSV`"));
    assert!(!runs[0].prompt.contains("This is a rerun"));
    // The pack: the issue, the SYS it cites, the intent, the design files.
    assert!(
        pack_file(&runs[0], "00-issue.md")
            .unwrap()
            .contains("Export as CSV")
    );
    assert!(
        pack_file(&runs[0], "10-SYS-5.md")
            .unwrap()
            .contains("list things")
    );
    assert!(
        pack_file(&runs[0], "12-feature.md")
            .unwrap()
            .contains("Then c")
    );
    assert!(
        pack_file(
            &runs[0],
            "15-design-docs_arc42_05-building-blocks_export.md"
        )
        .unwrap()
        .contains("A CSV writer")
    );
    assert!(pack_file(&runs[0], "30-owner-note.md").is_none());
    // Added to the same branch without force; no second PR.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 1);
        assert_eq!(
            (s.pushes[0].0.as_str(), s.pushes[0].2),
            ("feature/3", false)
        );
        assert!(s.prs.is_empty());
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys22_a_bad_plan_is_rejected_and_rerun_once_with_the_reason() {
    let cycle = PLAN.replace("after = []", "after = [\"cli\"]");
    let unknown = PLAN.replace("[\"writer\"]", "[\"nope\"]");
    let duplicate = PLAN.replace("id = \"cli\"", "id = \"writer\"");
    for (bad, reason) in [
        (cycle, "cycle"),
        (unknown, "nope"),
        (duplicate, "used twice"),
        (String::new(), "missing or empty"),
        ("[[story]]\nid = 1\n".to_string(), "not valid"),
    ] {
        let w = world().await;
        w.script(plan_commit(&bad));
        w.script(good());
        w.until(State::Cut).await;
        assert_eq!(w.state().await, State::Cut, "{reason}");
        let runs = w.runs();
        assert_eq!(runs.len(), 2, "{reason}");
        let note = pack_file(&runs[1], "30-owner-note.md").unwrap();
        assert!(note.contains("rejected") && note.contains(reason), "{note}");
        assert!(runs[1].prompt.contains("This is a rerun"));
        // Nothing was pushed for the rejected attempt.
        w.fake.with(|s| assert_eq!(s.pushes.len(), 1));
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys59_a_rerun_may_not_give_a_number_to_another_story() {
    let w = world().await;
    w.script(good());
    w.until(State::Cut).await;
    // Sent back: the rerun drops `cli` and gives its number to a new story.
    sqlx::query("update features set state = 'designed', input = 'again' where id = $1")
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let renamed = PLAN
        .replace("id = \"cli\"", "id = \"shell\"")
        .replace("Add the command.", "Add the shell command.");
    w.fake
        .with(|s| s.files.insert(PLAN_PATH.into(), renamed.clone()));
    w.script(plan_commit(&renamed));
    w.lane.tick(w.id).await.unwrap();
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Designed);
    let input = f.input.unwrap();
    assert!(input.contains("n = 2 was given to \"cli\""), "{input}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys22_a_file_outside_stories_toml_is_rejected_then_an_exception() {
    let w = world().await;
    for _ in 0..2 {
        let mut c = good();
        c.commits[0].files.push("src/lib.rs".into());
        w.script(c);
    }
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("designed"));
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(note.contains("src/lib.rs"), "{note}");
    w.fake.with(|s| assert!(s.pushes.is_empty()));
    w.design.with(|d| {
        assert_eq!(d.items[0].0, "exception");
        assert!(d.items[0].3.contains("run Cut again"));
    });

    // The owner retries: Cut runs again from `designed`.
    let item = w.design.of_kind("exception")[0];
    w.design.answer(item, "retry", None);
    w.script(good());
    w.until(State::Cut).await;
    assert_eq!(w.state().await, State::Cut);
    w.db.drop().await;
}

#[tokio::test]
async fn sys22_a_failed_cut_run_reruns_once_then_raises_an_exception() {
    let w = world().await;
    w.script(StepScript::failed(FailReason::AgentError, "boom"));
    w.script(StepScript::failed(FailReason::AgentError, "boom again"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Exception);
    assert_eq!(w.runs().len(), 2);
    w.design.answer(
        w.design.of_kind("exception")[0],
        "retry",
        Some("keep it small"),
    );
    w.script(good());
    w.until(State::Cut).await;
    let note = pack_file(&w.runs()[2], "30-owner-note.md").unwrap();
    assert!(note.contains("boom again") && note.contains("keep it small"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys23_no_adr_and_no_never_path_passes_t2_without_the_owner() {
    let w = world().await;
    w.script(good());
    w.until(State::CutOk).await;
    assert_eq!(w.state().await, State::CutOk);
    w.design.with(|d| assert!(d.items.is_empty()));
    assert_eq!(w.feature().await.inbox_item_id, None);
    w.db.drop().await;
}

#[tokio::test]
async fn sys23_an_added_adr_raises_one_cut_item() {
    let w = world().await;
    w.fake.with(|s| {
        s.pr_files.push(ADR.into());
        s.files
            .insert(ADR.into(), "# ADR-0009\n\nWe write CSV by hand.\n".into());
    });
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Cut);
    for _ in 0..3 {
        assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Waiting);
    }
    w.design.with(|d| {
        assert_eq!(d.items.len(), 1);
        let (kind, subject, _, body, options) = &d.items[0];
        assert_eq!((kind.as_str(), subject.as_str()), ("cut", "feature #3"));
        assert_eq!(options, &["approve", "send back", "drop"]);
        // SYS-30: the whole plan, the ADR text and the reasons; no link.
        for want in [
            "ADR-0009",
            "We write CSV by hand.",
            "writer: CSV writer",
            "cli: Export command",
            "After: writer",
            "src/cli.py, tests/test_export.py",
            "What it does: Add the command.",
            "Why you are asked: the pull request adds ADRs",
            "approve: the plan goes into the merge queue",
            "send back: Cut runs again with your note",
            "drop: the feature is dropped",
        ] {
            assert!(body.contains(want), "missing {want:?} in:\n{body}");
        }
        b42_inbox::assert_self_contained(body);
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys23_a_story_path_on_a_never_path_raises_one_cut_item() {
    for never in ["src/export/**", "src/**", "tests/test_export.py"] {
        let w = world().await;
        w.fake
            .with(|s| s.config = Some(format!("never = [\"{never}\"]\n")));
        w.script(good());
        assert_eq!(w.drive().await, Outcome::Waiting, "{never}");
        assert_eq!(w.state().await, State::Cut, "{never}");
        w.design.with(|d| {
            assert_eq!(d.items.len(), 1);
            assert!(d.items[0].3.contains("never path"), "{}", d.items[0].3);
        });
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys23_approve_moves_to_cut_ok() {
    let w = world().await;
    w.fake.with(|s| s.pr_files.push(ADR.into()));
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("cut")[0];
    w.design.answer(item, "approve", None);
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::CutOk);
    assert_eq!(f.inbox_item_id, None);
    w.db.drop().await;
}

#[tokio::test]
async fn bug425_an_answered_cut_item_keeps_its_case() {
    let w = world().await;
    // The row of the fake inbox's first item, there before the lane raises it.
    let row: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options) \
         values ('cut', 'feature #3', 't', 'b', '{approve,send back,drop}') returning id",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    w.fake.with(|s| s.pr_files.push(ADR.into()));
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("cut")[0];
    assert_eq!(item, row);
    let expected = Class::Case(Classified {
        case: Case::Cut,
        thing: Thing::Feature(w.id),
        options: ["approve", "send back", "drop"].map(String::from).to_vec(),
    });
    assert_eq!(classify(&w.db.pool, item).await.unwrap(), expected);

    w.design.answer(item, "approve", None);
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);

    // A replay asks what the answered item was about.
    assert_eq!(classify(&w.db.pool, item).await.unwrap(), expected);
    w.db.drop().await;
}

#[tokio::test]
async fn sys23_send_back_needs_a_note_then_reruns_cut_with_it() {
    let w = world().await;
    w.fake.with(|s| s.pr_files.push(ADR.into()));
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("cut")[0];

    // No note: refused, the feature stays at T2.
    w.design.answer(item, "send back", None);
    assert!(w.lane.tick(w.id).await.is_err());
    w.design.answer(item, "send back", Some("  "));
    assert!(w.lane.tick(w.id).await.is_err());
    assert_eq!(w.state().await, State::Cut);
    assert_eq!(w.feature().await.inbox_item_id, Some(item));

    // With a note: back to `designed`; Cut runs again with the note and the
    // plan it wrote before.
    w.design
        .answer(item, "send back", Some("Split the writer in two"));
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.state().await, State::Designed);
    assert_eq!(
        w.feature().await.input.as_deref(),
        Some("Split the writer in two")
    );
    w.script(good());
    w.fake.with(|s| s.pr_files.clear());
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        pack_file(&runs[1], "30-owner-note.md").unwrap(),
        "Split the writer in two"
    );
    assert!(
        pack_file(&runs[1], "20-previous-result.md")
            .unwrap()
            .contains("CSV writer")
    );
    assert!(runs[1].prompt.contains("This is a rerun"));
    // The rerun adds a commit on the branch: pushed twice, never forced.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 2);
        assert!(s.pushes.iter().all(|p| !p.2));
    });
    // T2 is asked again from the start: no ADR now, so it auto-passes.
    assert_eq!(w.state().await, State::Cut);
    w.until(State::CutOk).await;
    assert_eq!(w.state().await, State::CutOk);
    assert_eq!(w.design.of_kind("cut").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys23_drop_closes_the_pr_and_the_issue() {
    let w = world().await;
    w.fake.with(|s| s.pr_files.push(ADR.into()));
    w.script(good());
    w.drive().await;
    w.design.answer(w.design.of_kind("cut")[0], "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.state().await, State::Dropped);
    w.design.with(|d| assert_eq!(d.closed_prs.len(), 1));
    w.fake.with(|s| assert_eq!(s.closed.len(), 1));
    w.db.drop().await;
}

/// story_id, position, title, after, paths, spec, state
type Row = (
    String,
    i32,
    String,
    Vec<String>,
    Vec<String>,
    String,
    String,
);

fn in_queue(state: QueueState) -> QueueEntryState {
    QueueEntryState {
        state,
        detail: "why".into(),
    }
}

#[tokio::test]
async fn sys24_cut_ok_queues_the_design_pr_once() {
    let w = world().await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(in_queue(QueueState::Queued));
        // Would be a second entry if the lane queued again.
        s.queue_outcomes.push_back(in_queue(QueueState::Merged));
    });
    w.script(good());
    w.until(State::CutOk).await;
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    for _ in 0..4 {
        assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Waiting);
    }
    assert_eq!(w.state().await, State::CutOk);
    assert_eq!(w.feature().await.queue_entry_id, Some(1));
    w.fake
        .with(|s| assert_eq!(s.enqueued, [(101, "feature/3".to_string())]));
    assert_eq!(w.story_count().await, 0);
    w.db.drop().await;
}

#[tokio::test]
async fn sys24_a_merged_pr_loads_the_stories_and_plans_the_feature() {
    let w = world().await;
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Planned);
    assert_eq!(f.input, None);

    let rows: Vec<Row> = sqlx::query_as(
        "select story_id, position, title, after, paths, spec, state from stories \
             where feature_id = $1 order by position",
    )
    .bind(w.id)
    .fetch_all(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "writer");
    assert_eq!(rows[0].6, "waiting");
    assert_eq!(rows[1].0, "cli");
    assert_eq!(rows[1].3, ["writer"]);
    assert_eq!(rows[1].4, ["src/cli.py", "tests/test_export.py"]);
    assert_eq!(rows[1].5, "Add the command.");
    let links: Vec<(i32, Vec<String>)> =
        sqlx::query_as("select n, builds from stories where feature_id = $1 order by position")
            .bind(w.id)
            .fetch_all(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(
        links,
        [(1, vec!["SYS-5".into()]), (2, vec!["SYS-5".into()])]
    );
    w.fake.with(|s| assert_eq!(s.enqueued.len(), 1));
    // Planned is final: further ticks do nothing.
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Stopped);
    assert_eq!(w.story_count().await, 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys24_loading_twice_adds_nothing_and_keeps_story_state() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    sqlx::query("update stories set state = 'shipped' where story_id = 'writer'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    let plan = b42_feature::cut::parse_plan(PLAN).unwrap();
    load_stories(&w.db.pool, w.id, &plan).await.unwrap();
    assert_eq!(w.story_count().await, 2);
    let s: String = sqlx::query_scalar("select state from stories where story_id = 'writer'")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(s, "shipped");
    w.db.drop().await;
}

#[tokio::test]
async fn sys24_a_failed_queue_entry_raises_an_exception_and_retry_queues_again() {
    let w = world().await;
    w.fake
        .with(|s| s.queue_outcomes.push_back(in_queue(QueueState::Failed)));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("cut-ok"));
    w.design
        .answer(w.design.of_kind("exception")[0], "retry", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.state().await, State::Planned);
    w.fake.with(|s| assert_eq!(s.enqueued.len(), 2));
    assert_eq!(w.story_count().await, 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys22_a_cut_run_with_the_same_input_is_refused_by_the_step_runs_key() {
    // SYS-9 for the new step: the migration lets 'cut' in, and the feature's
    // unique key refuses the same input twice.
    let w = world().await;
    let insert = "insert into step_runs (feature_id, step, input_hash, status, model) \
                  values ($1, 'cut', 'h1', 'running', 'm')";
    sqlx::query(insert)
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert!(
        sqlx::query(insert)
            .bind(w.id)
            .execute(&w.db.pool)
            .await
            .is_err()
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_cut_without_a_handoff_is_rejected_and_a_good_cut_rebuilds_the_brief() {
    let w = world().await;
    w.script(good().without_handoff());
    w.script(good());
    w.until(State::Cut).await;
    assert_eq!(w.state().await, State::Cut);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs[0].handoff.as_deref(),
        Some("docs/features/3/handoffs/cut.md")
    );
    let note = pack_file(&runs[1], "30-owner-note.md").unwrap();
    assert!(note.contains("docs/features/3/handoffs/cut.md"), "{note}");
    // One push, one rebuild of the description of the existing pull request.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 1);
        assert_eq!(s.pr_edits.len(), 1);
        assert!(
            s.pr_edits[0]
                .1
                .contains("## Handoff `docs/features/3/handoffs/cut.md`")
        );
    });
    w.db.drop().await;
}

#[tokio::test]
async fn sys62_a_design_pr_sent_back_goes_to_cut_again_with_the_note() {
    let w = world().await;
    w.fake
        .with(|s| s.queue_outcomes.push_back(in_queue(QueueState::SentBack)));
    w.script(good());
    for _ in 0..10 {
        if w.state().await == State::CutOk {
            break;
        }
        w.lane.tick(w.id).await.unwrap();
    }
    w.lane.tick(w.id).await.unwrap();
    w.lane.tick(w.id).await.unwrap();
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Designed);
    assert_eq!(f.input.as_deref(), Some("why"));
    w.db.drop().await;
}
