mod common;

use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::{FailReason, Step, StepRequest};
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;
const FEATURE_MD: &str = "docs/features/3/feature.md";
const ADR_DIR: &str = "docs/arc42/09-decisions";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: FeatureLane,
    id: i64,
}

/// A feature whose T1 was approved: state `intent-ok`, design PR 101.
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
        "Users want a CSV, see SYS-5 and ADR-0008.",
    )
    .await
    .unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'intent-ok', pr_number = 101 where id = $1")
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
            FEATURE_MD.into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
        for (n, slug) in [(7, "seven"), (8, "eight")] {
            s.files.insert(
                format!("{ADR_DIR}/ADR-000{n}-{slug}.md"),
                format!("# ADR-000{n}: {slug}\n\nBody of {slug}.\n"),
            );
        }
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
    async fn drive(&self) -> Outcome {
        for _ in 0..30 {
            let o = self.lane.tick(self.id).await.unwrap();
            // `designed` is where Design ends; Cut has its own tests (cut.rs).
            if self.feature().await.state().unwrap() == State::Designed {
                return Outcome::Stopped;
            }
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("feature does not come to rest");
    }

    async fn feature(&self) -> Feature {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    fn script(&self, s: StepScript) {
        self.fake.with(|f| f.design.push_back(s));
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
}

fn pack_file(run: &StepRequest, name: &str) -> Option<String> {
    run.context_pack
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c.clone())
}

fn good() -> StepScript {
    StepScript::ok(vec![commit(
        "Design #3: Export as CSV",
        &[
            (
                "docs/arc42/05-building-blocks/export.md",
                &["## Export", "A CSV writer."],
            ),
            (
                "docs/arc42/09-decisions/ADR-0009-csv-export.md",
                &["# ADR-0009: CSV export", "ASSUMPTION: comma separated"],
            ),
        ],
    )])
}

fn elsewhere() -> StepScript {
    let mut c = good();
    c.commits[0].files.push("src/lib.rs".into());
    c
}

#[tokio::test]
async fn sys21_design_takes_intent_ok_to_designed_on_the_same_pr() {
    let w = world().await;
    w.script(good());
    // `designed` is the end of this story: Cut (F5) picks it up.
    assert_eq!(w.drive().await, Outcome::Stopped);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Designed);
    assert_eq!(f.pr_number, Some(101));
    assert_eq!((f.retries, f.input), (0, None));

    let runs = w.runs();
    assert_eq!(runs.len(), 1);
    // On the design branch, not the default one; the pack holds the issue,
    // the intent and the SYS and ADR it cites.
    assert_eq!(runs[0].base_branch, "feature/3");
    assert!(runs[0].prompt.contains("`Design #3: Export as CSV`"));
    assert!(!runs[0].prompt.contains("This is a rerun"));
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
        pack_file(&runs[0], "10-ADR-0008.md")
            .unwrap()
            .contains("Body of eight")
    );
    assert!(
        pack_file(&runs[0], "20-previous-result.md")
            .unwrap()
            .contains("Then c")
    );
    // The commit goes onto the same branch and PR: pushed without force, no
    // second pull request, no Inbox item.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 1);
        assert_eq!(
            (s.pushes[0].0.as_str(), s.pushes[0].2),
            ("feature/3", false)
        );
        assert!(s.prs.is_empty());
        assert!(
            s.comments
                .iter()
                .any(|(n, t)| *n == ISSUE && t.contains("#101"))
        );
    });
    w.design.with(|d| assert!(d.items.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_a_design_run_with_the_same_input_is_refused_by_the_step_runs_key() {
    // SYS-9 for the new step: the migration lets 'design' in, and the
    // feature's unique key refuses the same input twice.
    let w = world().await;
    let insert = "insert into step_runs (feature_id, step, input_hash, status, model) \
                  values ($1, 'design', 'h1', 'running', 'm')";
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
async fn sys21_a_same_input_refusal_raises_an_exception_without_a_rerun() {
    let w = world().await;
    w.script(StepScript::failed(FailReason::SameInput, "same input"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Exception);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_a_file_outside_the_allowed_set_is_rejected_then_rerun_once() {
    let w = world().await;
    w.script(elsewhere());
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    let note = pack_file(&runs[1], "30-owner-note.md").unwrap();
    assert!(
        note.contains("src/lib.rs") && note.contains("rejected"),
        "{note}"
    );
    assert!(runs[1].prompt.contains("This is a rerun"));
    // Nothing was pushed for the rejected attempt.
    w.fake.with(|s| assert_eq!(s.pushes.len(), 1));
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_requirements_and_the_feature_document_are_not_design_files() {
    for path in ["docs/requirements/system.md", FEATURE_MD] {
        let w = world().await;
        for _ in 0..2 {
            let mut c = good();
            c.commits[0].files.push(path.into());
            w.script(c);
        }
        assert_eq!(w.drive().await, Outcome::Waiting);
        assert_eq!(w.feature().await.state().unwrap(), State::Exception);
        w.fake.with(|s| assert!(s.pushes.is_empty()));
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys21_a_new_adr_gets_the_next_free_number() {
    let w = world().await;
    // ADR-0007 and ADR-0008 exist: 0010 skips a number, 0008 edits one.
    for bad in ["ADR-0010-skip.md", "ADR-0008-eight.md"] {
        w.script(StepScript::ok(vec![commit(
            "Design #3: Export as CSV",
            &[(&format!("{ADR_DIR}/{bad}"), &["# x"])],
        )]));
    }
    w.script(good());
    // First run rejected, rerun rejected: exception.
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Exception);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(note.contains("is 0009"), "{note}");
    w.design
        .with(|d| assert!(d.items[0].3.contains("existing ADR"), "{}", d.items[0].3));
    // The owner retries; the next run is good.
    let item = w.design.of_kind("exception")[0];
    w.design.answer(item, "retry", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_two_new_adrs_take_consecutive_numbers() {
    let w = world().await;
    w.script(StepScript::ok(vec![commit(
        "Design #3: Export as CSV",
        &[
            (&format!("{ADR_DIR}/ADR-0009-a.md"), &["# a"]),
            (&format!("{ADR_DIR}/ADR-0010-b.md"), &["# b"]),
        ],
    )]));
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_a_failed_design_run_reruns_once_then_raises_an_exception() {
    let w = world().await;
    w.script(StepScript::failed(FailReason::AgentError, "boom"));
    w.script(StepScript::failed(FailReason::AgentError, "boom again"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("intent-ok"));
    assert_eq!(w.runs().len(), 2);
    let ex = w.design.of_kind("exception");
    assert_eq!(ex.len(), 1);
    w.design.with(|d| {
        let (_, subject, _, body, options) = &d.items[0];
        assert_eq!(subject, "feature #3");
        assert!(body.contains("run Design again"), "{body}");
        assert_eq!(options, &["retry", "drop"]);
    });
    w.fake
        .with(|s| assert!(s.pushes.is_empty() && s.prs.is_empty()));

    // `retry` goes back to intent-ok: Design runs again with the text and the
    // owner's note as input, and reaches `designed`.
    w.design.answer(ex[0], "retry", Some("keep it short"));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    let note = pack_file(&w.runs()[2], "30-owner-note.md").unwrap();
    assert!(note.contains("boom again") && note.contains("keep it short"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys21_the_owners_t1_note_goes_to_design_in_the_pack() {
    let w = world().await;
    sqlx::query("update features set state = 'shaped', inbox_item_id = 1 where id = $1")
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.design.with(|d| {
        d.items.push((
            "intent".into(),
            "feature #3".into(),
            "t".into(),
            "b".into(),
            vec![],
        ))
    });
    w.design
        .answer(1, "approve", Some("Prefer the existing writer"));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    assert_eq!(
        pack_file(&w.runs()[0], "30-owner-note.md").unwrap(),
        "Prefer the existing writer"
    );
    assert_eq!(w.feature().await.input, None);
    w.db.drop().await;
}

#[tokio::test]
async fn ids_design_reserves_an_adr_block_after_the_folder_and_rejects_outside_it() {
    let w = world().await;
    // ADR-0007 and ADR-0008 exist: the block is 0009 to 0013, reserved once.
    w.script(StepScript::ok(vec![commit(
        "Design #3: Export as CSV",
        &[(&format!("{ADR_DIR}/ADR-0014-x.md"), &["# x"])],
    )]));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(note.contains("0009 to 0013"), "{note}");
    assert!(w.runs()[0].prompt.contains("ADR-0009 to ADR-0013"));
    let rows: Vec<(String, i32, i32)> =
        sqlx::query_as("select kind, first, count from feature_ids where feature_id = $1")
            .bind(w.id)
            .fetch_all(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(rows, [("ADR".into(), 9, 5)]);
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_design_without_a_handoff_is_rejected_and_rerun_once_then_an_exception() {
    let w = world().await;
    w.script(good().without_handoff());
    w.script(good().with_handoff("## State\nonly one section\n"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(
        note.contains("rejected") && note.contains("docs/features/3/handoffs/design.md"),
        "{note}"
    );
    // The second attempt names what is missing.
    assert!(f.detail.contains("lacks the sections"), "{}", f.detail);
    // The step asked for the path in its prompt and its request.
    assert!(
        w.runs()[0]
            .prompt
            .contains("`docs/features/3/handoffs/design.md`")
    );
    assert_eq!(
        w.runs()[0].handoff.as_deref(),
        Some("docs/features/3/handoffs/design.md")
    );
    // Nothing was pushed, nothing kept.
    w.fake.with(|s| {
        assert!(s.pushes.is_empty() && s.pr_edits.is_empty());
    });
    let kept: String = sqlx::query_scalar("select handoff from features where id = $1")
        .bind(w.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(kept, "");
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_the_handoff_does_not_count_as_a_file_design_may_not_touch() {
    // A feature that needs no arc42 change: one commit with no file of its own. The handoff
    // is its only file and is taken out before the paths are checked.
    let w = world().await;
    w.script(StepScript::ok(vec![commit(
        "Design #3: no arc42 change\n\nNothing to add.",
        &[],
    )]));
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_after_design_the_pr_description_is_rebuilt_and_the_handoff_is_kept() {
    let w = world().await;
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Stopped);
    let edits = w.fake.with(|s| s.pr_edits.clone());
    assert_eq!(edits.len(), 1);
    let (pr, body) = &edits[0];
    assert_eq!(*pr, 101);
    // The top section first, then the run line, the commits, each handoff in full.
    assert!(body.starts_with("Design for #3.\n\n"), "{body}");
    let (run, commits, handoff) = (
        body.find("Step design.").unwrap(),
        body.find("## Commits").unwrap(),
        body.find("## Handoff `docs/features/3/handoffs/design.md`")
            .unwrap(),
    );
    assert!(run < commits && commits < handoff, "{body}");
    assert!(body.contains("### Design #3: Export as CSV"));
    assert!(body.contains("## Owner answers"));
    let (text, step): (String, Option<String>) =
        sqlx::query_as("select handoff, handoff_step from features where id = $1")
            .bind(w.id)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert!(text.contains("## Next") && step.as_deref() == Some("design"));
    w.db.drop().await;
}
