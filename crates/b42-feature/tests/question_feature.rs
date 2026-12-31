//! Questions in the feature lane (#201): Design, Cut and Rebase handoffs ask the owner, and
//! the gate holds Shape, Design, Cut, Check, T1, T2 and the queueing until the answer is
//! written (arc42 06 "Where the gate is").

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, commit, merge_commit};
use b42_bug::ports::{FailReason, QueueEntryState, QueueState, Step, StepRequest};
use b42_bug::question::{Work, record};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox};
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

const FEATURE_MD: &str = "docs/features/3/feature.md";
const PLAN_PATH: &str = "docs/features/3/stories.toml";
const ARC42: &str = "docs/arc42/05-building-blocks/export.md";
const ADR: &str = "docs/arc42/09-decisions/ADR-0009-csv-export.md";
const SHAPE_HANDOFF: &str = "docs/features/3/handoffs/shape.md";
const DESIGN_HANDOFF: &str = "docs/features/3/handoffs/design.md";
const CUT_HANDOFF: &str = "docs/features/3/handoffs/cut.md";
const REBASE_HANDOFF: &str = "docs/features/3/handoffs/rebase.md";
/// The id of the first real Inbox item, apart from the ids of the fake Inbox.
const FIRST_ITEM: i64 = 4711;

const Q: &str = "Keep or drop the empty rows?";
const Q2: &str = "Comma or tab as separator?";
const NOTE: &str = "Keep them, as blank lines.";
const NOTE2: &str = "A comma, please.";

const PLAN: &str = "[[story]]\nid = \"writer\"\nn = 1\nbuilds = [\"SYS-5\"]\ntitle = \"CSV writer\"\nafter = []\n\
    paths = [\"src/export/**\"]\nspec = \"Write rows as CSV.\"\n";

/// A handoff with its four sections and `next` under `## Next`.
fn handoff(next: &str) -> String {
    format!(
        "# Handoff\n\n## State\nDone.\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n\
         ## Next\n{next}\n"
    )
}

fn asking(questions: &[&str]) -> String {
    let items: Vec<String> = questions
        .iter()
        .map(|q| format!("- QUESTION: {q}"))
        .collect();
    handoff(&items.join("\n"))
}

/// The fake Inbox of the lane, noting each toast and what was committed when it was shown.
struct Toasting {
    design: Arc<FakeDesign>,
    pool: PgPool,
    /// (item, whether the item was committed, state of the feature, rebased)
    toasts: Mutex<Vec<(i64, bool, String, bool)>>,
}

#[async_trait]
impl FeatureInbox for Toasting {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        self.design.raise(kind, subject, title, body, options).await
    }

    async fn answer(&self, item: i64) -> Result<Option<Answer>> {
        FeatureInbox::answer(&*self.design, item).await
    }

    async fn toast(&self, item: i64) -> Result<()> {
        let there: bool =
            sqlx::query_scalar("select exists (select 1 from inbox_items where id = $1)")
                .bind(item)
                .fetch_one(&self.pool)
                .await?;
        let (state, rebased): (String, bool) =
            sqlx::query_as("select state, rebased from features")
                .fetch_one(&self.pool)
                .await?;
        self.toasts
            .lock()
            .unwrap()
            .push((item, there, state, rebased));
        Ok(())
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    inbox: Arc<Toasting>,
    lane: FeatureLane,
    id: i64,
}

/// Feature #3 in `state`; from `shaped` on it has the design pull request 101.
async fn world(state: &str) -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    db.exec(&format!(
        "alter sequence inbox_items_id_seq restart with {FIRST_ITEM}"
    ))
    .await
    .unwrap();
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo_id, 3, "Export as CSV", "A CSV, see SYS-5.")
        .await
        .unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = $2, pr_number = $3 where id = $1")
        .bind(id)
        .bind(state)
        .bind((state != "idea").then_some(101))
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.files.insert(
            "docs/requirements/system.md".into(),
            "# System\n\n### SYS-5 The list\n\nTHE SYSTEM SHALL list things.\n".into(),
        );
        if state != "idea" {
            s.files.insert(
                FEATURE_MD.into(),
                "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
            );
            s.files
                .insert(ARC42.into(), "## Export\nA CSV writer.\n".into());
            s.files.insert(PLAN_PATH.into(), PLAN.into());
            s.pr_files = vec![ARC42.into(), FEATURE_MD.into()];
        }
        s.config = Some("never = [\"infra/**\"]\n".into());
    });
    let inbox = Arc::new(Toasting {
        design: design.clone(),
        pool: db.pool.clone(),
        toasts: Mutex::new(Vec::new()),
    });
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            inbox: inbox.clone(),
            host: design.clone(),
            queue: fake.clone(),
        },
    );
    World {
        db,
        fake,
        design,
        inbox,
        lane,
        id,
    }
}

impl World {
    async fn tick(&self) -> Outcome {
        self.lane.tick(self.id).await.unwrap()
    }

    /// Several passes of a held feature: each one only waits.
    async fn passes_wait(&self) {
        for pass in 0..3 {
            assert_eq!(self.tick().await, Outcome::Waiting, "pass {pass}");
        }
    }

    async fn feature(&self) -> Feature {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    async fn state(&self) -> State {
        self.feature().await.state().unwrap()
    }

    fn runs_of(&self, step: Step) -> Vec<StepRequest> {
        self.fake
            .with(|s| s.runs.iter().filter(|r| r.step == step).cloned().collect())
    }

    fn enqueued(&self) -> usize {
        self.fake.with(|s| s.enqueued.len())
    }

    fn file(&self, path: &str) -> String {
        self.fake.with(|s| s.files[path].clone())
    }

    /// The stored copy of the handoff and the step it is of.
    async fn stored(&self) -> (Option<String>, Option<String>) {
        sqlx::query_as("select handoff, handoff_step from features where id = $1")
            .bind(self.id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// (item, step, question) of every question item, the oldest first.
    async fn questions(&self) -> Vec<(i64, String, String)> {
        sqlx::query_as(
            "select i.id, q.step, q.question from inbox_items i \
             join questions q on q.inbox_item_id = i.id \
             where i.kind = 'question' and q.feature_id = $1 and q.story_id is null \
             order by i.id",
        )
        .bind(self.id)
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn question_items(&self) -> i64 {
        sqlx::query_scalar("select count(*) from inbox_items where kind = 'question'")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// The items the toasts were shown for; each was committed by then.
    fn toasted(&self) -> Vec<i64> {
        let toasts = self.inbox.toasts.lock().unwrap();
        assert!(
            toasts.iter().all(|t| t.1),
            "toast before commit: {toasts:?}"
        );
        toasts.iter().map(|t| t.0).collect()
    }

    async fn answer(&self, item: i64, note: &str) {
        b42_inbox::store::answer(&self.db.pool, item, "answer", Some(note))
            .await
            .unwrap();
    }

    /// A question of the feature that is already recorded, as a Design step asked it.
    async fn seed(&self, path: &str, question: &str) -> i64 {
        let mut tx = self.db.pool.begin().await.unwrap();
        let ids = record(
            &mut tx,
            &Work::Feature(self.id),
            Step::Design,
            Some("feature/3"),
            path,
            &asking(&[question]),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        ids[0]
    }

    /// The description of the pull request was last rebuilt with `note` in it.
    fn assert_description_has(&self, note: &str) {
        let (pr, body) = self
            .fake
            .with(|s| s.pr_edits.last().cloned())
            .expect("the description was rebuilt");
        assert_eq!(pr, 101);
        assert!(body.contains(note), "{body}");
    }
}

/// `## Owner answers` of `text` has the question and the note.
fn assert_answered(text: &str, question: &str, note: &str) {
    let start = text.find("## Owner answers").expect("the section");
    let end = text.find("## Next").expect("the next section");
    let section = &text[start..end];
    assert!(section.contains(question), "{text}");
    assert!(section.contains(note), "{text}");
}

fn assert_in_pack(run: &StepRequest, question: &str, note: &str) {
    assert!(
        run.context_pack
            .iter()
            .any(|(_, t)| t.contains(question) && t.contains(note)),
        "the pack of {} lacks the answer: {:?}",
        run.step.as_str(),
        run.context_pack
    );
}

fn shape_script() -> StepScript {
    StepScript::ok(vec![commit(
        "Shape #3: Export as CSV",
        &[
            (
                FEATURE_MD,
                &[
                    "# Export as CSV",
                    "Serves: StR-1",
                    "## Acceptance demo",
                    "- Given a list",
                    "- When I export",
                    "- Then a CSV downloads",
                ],
            ),
            ("docs/requirements/stakeholder.md", &["### StR-1 Export"]),
            ("docs/requirements/system.md", &["### SYS-6 Export"]),
        ],
    )])
}

fn design_script() -> StepScript {
    StepScript::ok(vec![commit(
        "Design #3: Export as CSV",
        &[(ARC42, &["## Export"])],
    )])
}

fn cut_script() -> StepScript {
    let lines: Vec<&str> = PLAN.lines().collect();
    StepScript::ok(vec![commit(
        "Cut #3: Export as CSV",
        &[(PLAN_PATH, &lines)],
    )])
}

fn rebase_script() -> StepScript {
    StepScript::ok(vec![merge_commit(
        "Merge origin/main into feature/3",
        &[(ARC42, &["## Export"])],
        "main0",
    )])
}

fn conflict() -> QueueEntryState {
    QueueEntryState {
        state: QueueState::Failed,
        detail: "conflict with main".into(),
    }
}

#[tokio::test]
async fn shape_asks_nothing_only_the_intent_item_is_raised() {
    let w = world("idea").await;
    w.fake.with(|s| {
        s.shape
            .push_back(shape_script().with_handoff(&asking(&["Which format?"])));
        s.design
            .push_back(design_script().with_handoff(&asking(&[Q])));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs_of(Step::Check).len(), 1);
    assert!(w.file(SHAPE_HANDOFF).contains("QUESTION: Which format?"));
    let intent = w.design.of_kind("intent");
    assert_eq!(intent.len(), 1);
    assert_eq!(w.question_items().await, 0);
    assert!(w.toasted().is_empty());

    // The same feature asks from Design on: that is the only question there is.
    w.design.answer(intent[0], "approve", None);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Designed);
    let asked = w.questions().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].1.as_str(), asked[0].2.as_str()), ("design", Q));
    assert_eq!(w.question_items().await, 1);
    w.db.drop().await;
}

#[tokio::test]
async fn no_question_notes_raise_no_item_and_the_next_step_starts() {
    let w = world("intent-ok").await;
    let notes = "- The owner may want TSV later.\n- question: in lower case is a note.";
    w.fake.with(|s| {
        s.design
            .push_back(design_script().with_handoff(&handoff(notes)));
        s.cut.push_back(cut_script().with_handoff(&asking(&[Q])));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.question_items().await, 0);
    assert!(w.toasted().is_empty());
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.runs_of(Step::Cut).len(), 1);
    // Only the marked question of Cut is one.
    let asked = w.questions().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].1.as_str(), asked[0].2.as_str()), ("cut", Q));
    w.db.drop().await;
}

#[tokio::test]
async fn a_design_question_stops_cut_until_answered() {
    let w = world("intent-ok").await;
    w.fake.with(|s| {
        s.design
            .push_back(design_script().with_handoff(&asking(&[Q])));
        s.cut
            .push_back(StepScript::failed(FailReason::AgentError, "boom"));
        s.cut.push_back(cut_script());
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Designed);
    let asked = w.questions().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].1.as_str(), asked[0].2.as_str()), ("design", Q));
    assert_eq!(w.toasted(), [asked[0].0]);
    assert_eq!(w.inbox.toasts.lock().unwrap()[0].2, "designed");

    w.passes_wait().await;
    assert_eq!(w.state().await, State::Designed);
    assert!(w.runs_of(Step::Cut).is_empty());
    assert!(w.design.of_kind("cut").is_empty());

    w.answer(asked[0].0, NOTE).await;
    // The first Cut run fails, so the stored copy is still the one of Design.
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_answered(&w.file(DESIGN_HANDOFF), Q, NOTE);
    let (stored, step) = w.stored().await;
    assert_eq!(step.as_deref(), Some("design"));
    assert_answered(&stored.unwrap(), Q, NOTE);
    w.assert_description_has(NOTE);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Cut);
    let runs = w.runs_of(Step::Cut);
    assert_eq!(runs.len(), 2);
    for run in &runs {
        assert_in_pack(run, Q, NOTE);
    }
    // Check, a later step too, gets it as well.
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_in_pack(&w.runs_of(Step::Check)[0], Q, NOTE);
    w.db.drop().await;
}

#[tokio::test]
async fn a_cut_question_stops_check_and_the_auto_pass_of_t2_and_the_queue() {
    let w = world("designed").await;
    w.fake
        .with(|s| s.cut.push_back(cut_script().with_handoff(&asking(&[Q]))));
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Cut);
    let asked = w.questions().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].1.as_str(), asked[0].2.as_str()), ("cut", Q));
    assert_eq!(w.toasted(), [asked[0].0]);
    assert_eq!(w.inbox.toasts.lock().unwrap()[0].2, "cut");

    w.passes_wait().await;
    assert_eq!(w.state().await, State::Cut);
    assert!(w.runs_of(Step::Check).is_empty());
    assert!(w.design.of_kind("cut").is_empty());
    assert_eq!(w.enqueued(), 0);

    w.answer(asked[0].0, NOTE).await;
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::CutOk);
    assert_answered(&w.file(CUT_HANDOFF), Q, NOTE);
    let (stored, step) = w.stored().await;
    assert_eq!(step.as_deref(), Some("cut"));
    assert_answered(&stored.unwrap(), Q, NOTE);
    assert_in_pack(&w.runs_of(Step::Check)[0], Q, NOTE);
    // Nothing pushed after the gate wrote: the gate's own rebuild shows the answer.
    w.assert_description_has(NOTE);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.enqueued(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn a_cut_question_raises_no_cut_item_until_every_question_is_answered() {
    let w = world("designed").await;
    w.fake.with(|s| {
        s.files.insert(ADR.into(), "# ADR-0009: CSV\n".into());
        s.pr_files.push(ADR.into());
        s.cut
            .push_back(cut_script().with_handoff(&asking(&[Q, Q2])));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    let asked = w.questions().await;
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(w.toasted(), [asked[0].0, asked[1].0]);

    w.passes_wait().await;
    w.answer(asked[0].0, NOTE).await;
    w.passes_wait().await;
    assert!(w.runs_of(Step::Check).is_empty());
    assert!(w.design.of_kind("cut").is_empty());

    w.answer(asked[1].0, NOTE2).await;
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.design.of_kind("cut").len(), 1);
    let file = w.file(CUT_HANDOFF);
    assert_answered(&file, Q, NOTE);
    assert_answered(&file, Q2, NOTE2);
    let (stored, _) = w.stored().await;
    assert_answered(stored.as_deref().unwrap(), Q2, NOTE2);
    w.db.drop().await;
}

#[tokio::test]
async fn a_rebase_question_stops_the_queueing_until_answered() {
    let w = world("cut-ok").await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(conflict());
        s.rebase
            .push_back(rebase_script().with_handoff(&asking(&[Q])));
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Advanced);
    let asked = w.questions().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!((asked[0].1.as_str(), asked[0].2.as_str()), ("rebase", Q));
    assert_eq!(w.toasted(), [asked[0].0]);
    assert!(
        w.inbox.toasts.lock().unwrap()[0].3,
        "saved before the toast"
    );

    w.passes_wait().await;
    assert_eq!(w.enqueued(), 1);

    w.answer(asked[0].0, NOTE).await;
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.enqueued(), 2);
    assert_answered(&w.file(REBASE_HANDOFF), Q, NOTE);
    let (stored, step) = w.stored().await;
    assert_eq!(step.as_deref(), Some("rebase"));
    assert_answered(&stored.unwrap(), Q, NOTE);
    w.assert_description_has(NOTE);
    w.db.drop().await;
}

#[tokio::test]
async fn the_answer_is_in_the_pack_of_a_later_rebase() {
    let w = world("cut-ok").await;
    let item = w.seed(DESIGN_HANDOFF, Q).await;
    w.answer(item, NOTE).await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(conflict());
        s.rebase.push_back(rebase_script());
    });
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_in_pack(&w.runs_of(Step::Rebase)[0], Q, NOTE);
    w.db.drop().await;
}

/// The gate before each step of the lane: with an open question nothing happens, once it is
/// answered the step goes on.
#[tokio::test]
async fn an_open_question_stops_shape_design_cut_check_t1_t2_and_queueing() {
    for state in ["idea", "intent-ok", "designed", "shaped", "cut", "cut-ok"] {
        let w = world(state).await;
        w.fake.with(|s| {
            s.shape.push_back(shape_script());
            s.design.push_back(design_script());
            s.cut.push_back(cut_script());
        });
        let item = w.seed(DESIGN_HANDOFF, Q).await;
        w.passes_wait().await;
        assert_eq!(w.feature().await.state, state);
        w.fake
            .with(|s| assert!(s.runs.is_empty(), "{state}: a run"));
        w.design
            .with(|d| assert!(d.items.is_empty(), "{state}: an item"));
        assert_eq!(w.enqueued(), 0, "{state}");

        w.answer(item, NOTE).await;
        w.tick().await;
        match state {
            "idea" => assert_eq!(w.runs_of(Step::Shape).len(), 1),
            "intent-ok" => assert_in_pack(&w.runs_of(Step::Design)[0], Q, NOTE),
            "designed" => assert_in_pack(&w.runs_of(Step::Cut)[0], Q, NOTE),
            "shaped" => {
                assert_in_pack(&w.runs_of(Step::Check)[0], Q, NOTE);
                assert_eq!(w.design.of_kind("intent").len(), 1);
            }
            "cut" => {
                assert_in_pack(&w.runs_of(Step::Check)[0], Q, NOTE);
                assert_eq!(w.state().await, State::CutOk);
            }
            _ => assert_eq!(w.enqueued(), 1),
        }
        w.db.drop().await;
    }
}

/// With the head already checked, the gate still stands before the item and the auto-pass.
#[tokio::test]
async fn an_open_question_stops_raising_t1_and_t2_of_a_checked_head() {
    for (state, kind) in [("shaped", "intent"), ("cut", "cut")] {
        let w = world(state).await;
        // An ADR in the pull request: T2 asks the owner.
        w.fake.with(|s| {
            s.files.insert(ADR.into(), "# ADR-0009: CSV\n".into());
            s.pr_files.push(ADR.into());
        });
        assert_eq!(w.tick().await, Outcome::Waiting);
        sqlx::query("update features set inbox_item_id = null where id = $1")
            .bind(w.id)
            .execute(&w.db.pool)
            .await
            .unwrap();
        let item = w.seed(DESIGN_HANDOFF, Q).await;
        w.passes_wait().await;
        assert_eq!(w.design.of_kind(kind).len(), 1, "{state}");
        w.answer(item, NOTE).await;
        assert_eq!(w.tick().await, Outcome::Waiting);
        assert_eq!(w.design.of_kind(kind).len(), 2, "{state}");
        assert_eq!(w.runs_of(Step::Check).len(), 1, "{state}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn the_description_is_rebuilt_when_the_gate_wrote_and_still_holds() {
    let w = world("designed").await;
    w.fake.with(|s| {
        s.files.insert(DESIGN_HANDOFF.into(), asking(&[Q]));
        s.files.insert(CUT_HANDOFF.into(), asking(&[Q2]));
        s.cut.push_back(cut_script());
    });
    let answered = w.seed(DESIGN_HANDOFF, Q).await;
    w.seed(CUT_HANDOFF, Q2).await;
    w.answer(answered, NOTE).await;
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert!(w.runs_of(Step::Cut).is_empty());
    assert_answered(&w.file(DESIGN_HANDOFF), Q, NOTE);
    w.assert_description_has(NOTE);
    w.db.drop().await;
}

/// The result, the stored handoff and the questions are saved together or not at all: once
/// the insert of the question fails, once the save of the feature.
#[tokio::test]
async fn questions_are_saved_in_one_transaction_with_the_result_and_the_handoff() {
    let fail_question = "create trigger refuse before insert on questions \
                         for each row execute function refuse()";
    let fail_result = "create trigger refuse before update on features for each row \
                       when (new.state is distinct from old.state \
                       or new.rebased is distinct from old.rebased) execute function refuse()";
    for state in ["intent-ok", "designed", "cut-ok"] {
        for trigger in [fail_question, fail_result] {
            let w = world(state).await;
            let asked = asking(&[Q]);
            w.fake.with(|s| {
                s.design.push_back(design_script().with_handoff(&asked));
                s.cut.push_back(cut_script().with_handoff(&asked));
                s.queue_outcomes.push_back(conflict());
                s.rebase.push_back(rebase_script().with_handoff(&asked));
            });
            if state == "cut-ok" {
                assert_eq!(w.tick().await, Outcome::Advanced);
            }
            w.db.exec(
                "create function refuse() returns trigger language plpgsql as \
                 $$ begin raise exception 'refused by the test'; end $$",
            )
            .await
            .unwrap();
            w.db.exec(trigger).await.unwrap();

            let result = w.lane.tick(w.id).await;
            assert!(result.is_err(), "{state}, {trigger}: {result:?}");
            let f = w.feature().await;
            assert_eq!((f.state.as_str(), f.rebased), (state, false), "{trigger}");
            assert_eq!(
                w.stored().await,
                (Some(String::new()), None),
                "{state}, {trigger}"
            );
            assert_eq!(w.question_items().await, 0, "{state}, {trigger}");
            assert!(w.toasted().is_empty(), "{state}, {trigger}");
            w.db.drop().await;
        }
    }
}
