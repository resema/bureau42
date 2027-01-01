//! Who answered (F179, arc42 08 "Who answered", ADR-0035 points 8 and 9): the
//! feature lane passes bureau42's notes on as unconfirmed, the pack names their
//! file, and T2 does not pass on its own over a StR change.

mod common;

use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::{FailReason, QueueEntryState, QueueState, Step, StepRequest};
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use b42_inbox::store::NewItem;
use b42_inbox::{Author, author_words};
use b42_pack::BUREAU42_MARKER;
use common::TestDb;
use std::sync::Arc;

const AUTO: &str = "30-auto-note.md";
const OWNER: &str = "30-owner-note.md";
const FEATURE_MD: &str = "docs/features/3/feature.md";
const PLAN_PATH: &str = "docs/features/3/stories.toml";
const ARC42: &str = "docs/arc42/05-building-blocks/export.md";
const STR: &str = "docs/requirements/stakeholder.md";
const ADR: &str = "docs/arc42/09-decisions/ADR-0009-csv-export.md";
const PLAN: &str = "[[story]]\nid = \"writer\"\nn = 1\nbuilds = [\"SYS-5\"]\ntitle = \"CSV writer\"\nafter = []\n\
    paths = [\"src/export/**\"]\nspec = \"Write rows as CSV.\"\n";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: FeatureLane,
    id: i64,
}

/// Feature #3 with its design pull request 101, in `state`.
async fn world(state: &str) -> World {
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
    let id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = $2, pr_number = 101 where id = $1")
        .bind(id)
        .bind(state)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        for (path, text) in [
            (
                "docs/requirements/system.md",
                "# System\n\n### SYS-5 The list\n\nTHE SYSTEM SHALL list things.\n",
            ),
            (STR, "# Stakeholder\n\n### StR-1 Lists\n\nI want lists.\n"),
            (
                FEATURE_MD,
                "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n",
            ),
            (ARC42, "## Export\nA CSV writer.\n"),
            (PLAN_PATH, PLAN),
        ] {
            s.files.insert(path.into(), text.into());
        }
        s.pr_files = vec![ARC42.into(), FEATURE_MD.into()];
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
    async fn tick(&self) -> Outcome {
        self.lane.tick(self.id).await.unwrap()
    }

    async fn drive(&self) -> Outcome {
        for _ in 0..30 {
            let o = self.tick().await;
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("feature does not come to rest");
    }

    async fn feature(&self) -> Feature {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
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

    /// The next run of every feature step ends over budget: only its request matters.
    fn over_budget(&self) {
        let failed = || StepScript::failed(FailReason::Budget, "over budget");
        self.fake.with(|f| {
            f.shape.push_back(failed());
            f.design.push_back(failed());
            f.cut.push_back(failed());
        });
    }

    /// The answer of the owner (`None`) or of bureau42 with its decision number.
    fn answer_by(&self, decision: Option<i64>, item: i64, option: &str, note: Option<&str>) {
        match decision {
            Some(d) => self.design.answer_as_bureau42(item, option, note, d),
            None => self.design.answer(item, option, note),
        }
    }

    /// The T1 item as the Inbox of the daemon holds it too: the row, its answer and, for
    /// bureau42, the record of the decision. Returns the decision number.
    async fn record_t1(&self, by_bureau42: bool) -> i64 {
        let item = NewItem {
            kind: "intent".into(),
            subject: "feature #3".into(),
            title: "Intent of F3".into(),
            body: "b".into(),
            options: vec!["approve".into(), "send back".into(), "drop".into()],
        };
        let id = b42_inbox::store::add(&self.db.pool, &item).await.unwrap();
        assert_eq!(id, self.design.of_kind("intent")[0]);
        if !by_bureau42 {
            b42_inbox::store::answer(&self.db.pool, id, "approve", None)
                .await
                .unwrap();
            return 0;
        }
        let mut conn = self.db.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, id, "approve", None)
            .await
            .unwrap();
        sqlx::query_scalar(
            "insert into auto_decisions \
             (period, item_id, item_case, thing, asked, answer, why, undo, critical) \
             values (1, $1, 'intent', 'feature #3', 'T1', 'approve', 'w', 'u', true) \
             returning number",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    }
}

fn words(decision: i64) -> String {
    author_words(Author::Bureau42 {
        decision,
        kept: false,
    })
}

fn pack_file(run: &StepRequest, name: &str) -> Option<String> {
    run.context_pack
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c.clone())
}

/// The run's note is in the file of its author: for bureau42 (a decision number) with its
/// words and never as the owner's, for the owner without bureau42's words.
fn assert_note(run: &StepRequest, decision: Option<i64>, note: &str) {
    let names: Vec<&str> = run.context_pack.iter().map(|(n, _)| n.as_str()).collect();
    let (file, other) = match decision {
        Some(_) => (AUTO, OWNER),
        None => (OWNER, AUTO),
    };
    let text = pack_file(run, file).unwrap_or_else(|| panic!("no {file} in {names:?}"));
    assert!(text.contains(note), "{text}");
    assert!(pack_file(run, other).is_none(), "{names:?}");
    assert!(run.prompt.contains(note), "{}", run.prompt);
    match decision {
        Some(d) => {
            assert!(text.contains(&words(d)), "{text}");
            assert!(!text.contains("Owner's note"), "{text}");
            assert!(run.prompt.contains(&words(d)), "{}", run.prompt);
        }
        None => assert!(!text.contains("bureau42 in auto mode"), "{text}"),
    }
}

#[tokio::test]
async fn f179_a_send_back_at_t1_reaches_the_shape_rerun_in_the_note_file_of_its_author() {
    // The author function words bureau42 with the marker of the pack; a kept decision
    // reads as the owner's.
    assert!(words(7).contains(BUREAU42_MARKER), "{}", words(7));
    let kept = author_words(Author::Bureau42 {
        decision: 7,
        kept: true,
    });
    assert!(!kept.contains(BUREAU42_MARKER), "{kept}");
    for decision in [None, Some(7)] {
        let w = world("shaped").await;
        assert_eq!(w.drive().await, Outcome::Waiting);
        let item = w.design.of_kind("intent")[0];
        w.answer_by(decision, item, "send back", Some("Also export as TSV"));
        w.over_budget();
        assert_eq!(w.tick().await, Outcome::Advanced);
        w.tick().await;
        let runs = w.runs();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].step, Step::Shape);
        assert_note(&runs[0], decision, "Also export as TSV");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_a_note_on_the_t1_approval_reaches_design_in_the_note_file_of_its_author() {
    for decision in [None, Some(8)] {
        let w = world("shaped").await;
        assert_eq!(w.drive().await, Outcome::Waiting);
        let item = w.design.of_kind("intent")[0];
        w.answer_by(
            decision,
            item,
            "approve",
            Some("Prefer the existing writer"),
        );
        w.over_budget();
        assert_eq!(w.tick().await, Outcome::Advanced);
        w.tick().await;
        let runs = w.runs();
        assert_eq!(runs[0].step, Step::Design);
        assert_note(&runs[0], decision, "Prefer the existing writer");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_a_send_back_at_t2_reaches_the_cut_rerun_in_the_note_file_of_its_author() {
    for decision in [None, Some(9)] {
        let w = world("designed").await;
        w.fake.with(|s| {
            s.pr_files.push(ADR.into());
            s.files.insert(ADR.into(), "# ADR-0009\n\nCSV.\n".into());
            let lines: Vec<&str> = PLAN.lines().collect();
            s.cut.push_back(StepScript::ok(vec![commit(
                "Cut #3: Export as CSV",
                &[(PLAN_PATH, &lines)],
            )]));
        });
        assert_eq!(w.drive().await, Outcome::Waiting);
        let item = w.design.of_kind("cut")[0];
        w.answer_by(decision, item, "send back", Some("Split the writer"));
        w.over_budget();
        assert_eq!(w.tick().await, Outcome::Advanced);
        w.tick().await;
        let runs = w.runs();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[1].step, Step::Cut);
        assert_note(&runs[1], decision, "Split the writer");
        w.db.drop().await;
    }
    // The same send-back from the queue: its text names the author.
    for decision in [None, Some(4)] {
        let w = world("cut-ok").await;
        let detail = match decision {
            Some(d) => format!("{}: Keep the plan small", words(d)),
            None => "Keep the plan small".into(),
        };
        w.fake.with(|s| {
            s.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::SentBack,
                detail,
            })
        });
        w.over_budget();
        assert_eq!(w.tick().await, Outcome::Advanced);
        assert_eq!(w.tick().await, Outcome::Advanced);
        w.tick().await;
        let runs = w.runs();
        assert_eq!(runs[0].step, Step::Cut);
        assert_note(&runs[0], decision, "Keep the plan small");
        w.db.drop().await;
    }
}

/// Feature #3 whose first Shape run ran over budget, waiting at its exception.
async fn stopped_in_shape(reruns: usize) -> World {
    let w = world("idea").await;
    sqlx::query("update features set pr_number = null where id = $1")
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    for _ in 0..=reruns {
        w.over_budget();
    }
    assert_eq!(w.drive().await, Outcome::Waiting);
    w
}

#[tokio::test]
async fn f179_bureau42s_retry_of_a_feature_reruns_with_its_words_and_decision_number() {
    let w = stopped_in_shape(1).await;
    w.answer_by(
        None,
        w.design.of_kind("exception")[0],
        "retry",
        Some("keep it short"),
    );
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_note(&w.runs()[1], None, "keep it short");
    w.db.drop().await;

    let w = stopped_in_shape(2).await;
    w.design
        .answer_as_bureau42(w.design.of_kind("exception")[0], "retry", None, 1);
    assert_eq!(w.drive().await, Outcome::Waiting);
    w.design.answer_as_bureau42(
        w.design.of_kind("exception")[1],
        "retry",
        Some("keep it short"),
        2,
    );
    assert_eq!(w.drive().await, Outcome::Waiting);

    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    assert_note(&runs[1], Some(1), "over budget");
    assert_note(&runs[2], Some(2), "keep it short");
    assert_ne!(runs[1].prompt, runs[2].prompt);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_a_str_change_after_bureau42_approved_t1_raises_the_cut_item() {
    // (bureau42 approved T1, the pull request changes stakeholder.md, T2 asks)
    for (by_bureau42, changes_str, asks) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let case = format!("by bureau42: {by_bureau42}, StR changed: {changes_str}");
        let w = world("shaped").await;
        if changes_str {
            w.fake.with(|s| s.pr_files.push(STR.into()));
        }
        assert_eq!(w.drive().await, Outcome::Waiting, "{case}");
        let item = w.design.of_kind("intent")[0];
        let decision = w.record_t1(by_bureau42).await;
        w.answer_by(by_bureau42.then_some(decision), item, "approve", None);
        w.fake.with(|s| {
            s.design.push_back(StepScript::ok(vec![commit(
                "Design #3: Export as CSV",
                &[(ARC42, &["## Export", "A CSV writer."])],
            )]));
            let lines: Vec<&str> = PLAN.lines().collect();
            s.cut.push_back(StepScript::ok(vec![commit(
                "Cut #3: Export as CSV",
                &[(PLAN_PATH, &lines)],
            )]));
        });
        for _ in 0..30 {
            let state = w.feature().await.state().unwrap();
            if state == State::CutOk || !w.design.of_kind("cut").is_empty() {
                break;
            }
            w.tick().await;
        }
        let cuts = w.design.of_kind("cut");
        let state = w.feature().await.state().unwrap();
        if asks {
            assert_eq!(cuts.len(), 1, "{case}");
            assert_eq!(state, State::Cut, "{case}");
            assert_eq!(w.tick().await, Outcome::Waiting, "{case}");
            w.design.with(|d| {
                let body = &d.items[cuts[0] as usize - 1].3;
                assert!(body.contains("stakeholder"), "{body}");
            });
        } else {
            assert!(cuts.is_empty(), "{case}");
            assert_eq!(state, State::CutOk, "{case}");
        }
        w.db.drop().await;
    }
}
