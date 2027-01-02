mod common;

use b42_auto::classify::{Case, Class, Classified, Thing, classify};
use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::{FailReason, Step, StepRequest};
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;
const TITLE: &str = "Export as CSV";
const FEATURE_MD: &str = "docs/features/3/feature.md";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: FeatureLane,
    id: i64,
}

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
        TITLE,
        "Users want a CSV of the list, see SYS-5.",
    )
    .await
    .unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    fake.with(|s| {
        s.files.insert(
            "docs/requirements/system.md".into(),
            "# System\n\n### SYS-5 The list\n\nTHE SYSTEM SHALL list things.\n".into(),
        );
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
    /// Tick until the feature waits or stops.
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
        self.fake.with(|f| f.shape.push_back(s));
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
        "Shape #3: Export as CSV",
        &[
            (
                FEATURE_MD,
                &[
                    "# Export as CSV",
                    "## Assumptions",
                    "- ASSUMPTION: comma separated",
                    "Serves: StR-1",
                    "## Acceptance demo",
                    "- Given a list of three items",
                    "- When I press export",
                    "- Then a CSV with three rows downloads",
                ],
            ),
            ("docs/requirements/stakeholder.md", &["### StR-1 Export"]),
            ("docs/requirements/system.md", &["### SYS-6 Export"]),
        ],
    )])
}

fn design_ok() -> StepScript {
    StepScript::ok(vec![commit(
        "Design #3: Export as CSV",
        &[("docs/arc42/05-building-blocks/export.md", &["## Export"])],
    )])
}

fn no_demo() -> StepScript {
    StepScript::ok(vec![commit(
        "Shape #3: Export as CSV",
        &[(
            FEATURE_MD,
            &["# Export as CSV", "## Acceptance demo", "It exports."],
        )],
    )])
}

fn elsewhere() -> StepScript {
    let mut c = good();
    c.commits[0].files.push("src/lib.rs".into());
    c
}

#[tokio::test]
async fn sys17_shape_takes_an_idea_to_shaped_and_raises_one_intent_item() {
    let w = world().await;
    assert_eq!(w.feature().await.state().unwrap(), State::Idea);
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);

    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Shaped);
    assert_eq!(f.pr_number, Some(101));
    // The branch is new: pushed with force; the PR title follows SYS-17.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 1);
        assert_eq!((s.pushes[0].0.as_str(), s.pushes[0].2), ("feature/3", true));
        assert_eq!(s.prs[0].0, "Design #3: Export as CSV");
        assert!(
            s.comments
                .iter()
                .any(|(n, t)| *n == ISSUE && t.contains("#101"))
        );
    });
    // The run: Shape step, from the default branch, pack of SYS-25.
    let runs = w.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].base_branch, "main");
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
    assert!(runs[0].prompt.contains("`Shape #3: Export as CSV`"));
    assert!(!runs[0].prompt.contains("This is a rerun"));

    // SYS-19, SYS-26: exactly one item of kind intent, linked to the PR.
    assert_eq!(w.design.of_kind("intent").len(), 1);
    w.design.with(|d| {
        let (kind, subject, _, body, options) = &d.items[0];
        assert_eq!((kind.as_str(), subject.as_str()), ("intent", "feature #3"));
        // SYS-30: the whole intent, the new entries, what each answer does; no link.
        for want in [
            "# Export as CSV",
            "## Assumptions",
            "ASSUMPTION: comma separated",
            "## Acceptance demo",
            "Then a CSV with three rows downloads",
            "New stakeholder requirements:",
            "### StR-1 Export",
            "New system requirements:",
            "### SYS-6 Export",
            "approve: Design runs next",
            "send back: Shape runs again with your note",
            "drop: the feature is dropped",
        ] {
            assert!(body.contains(want), "missing {want:?} in:\n{body}");
        }
        b42_inbox::assert_self_contained(body);
        assert_eq!(options, &["approve", "send back", "drop"]);
    });
    // More ticks while the owner has not answered raise nothing new.
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.design.of_kind("intent").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys18_a_demo_without_given_when_then_reruns_once_with_the_rejection() {
    let w = world().await;
    w.script(no_demo());
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Shaped);

    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    let note = pack_file(&runs[1], "30-owner-note.md").unwrap();
    assert!(
        note.contains("rejected") && note.contains("Given/When/Then"),
        "{note}"
    );
    assert!(runs[1].prompt.contains("This is a rerun"));
    assert!(runs[1].prompt.contains("Given/When/Then"));
    // Nothing was pushed for the rejected attempt.
    w.fake.with(|s| assert_eq!(s.pushes.len(), 1));
    assert_eq!(w.design.of_kind("exception").len(), 0);
    w.db.drop().await;
}

#[tokio::test]
async fn sys18_a_second_rejection_raises_an_exception() {
    let w = world().await;
    w.script(no_demo());
    w.script(no_demo());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("idea"));
    assert_eq!(w.runs().len(), 2);
    let ex = w.design.of_kind("exception");
    assert_eq!(ex.len(), 1);
    // SYS-30: what happened, what was tried, the error text, what each option does.
    w.design.with(|d| {
        let body = &d.items[0].3;
        for want in [
            "What happened: Shape rejected",
            "What was tried: Shape ran after one automatic rerun",
            "has no scenario in Given/When/Then form",
            "retry: run Shape again",
            "drop: the feature is dropped",
        ] {
            assert!(body.contains(want), "missing {want:?} in:\n{body}");
        }
        b42_inbox::assert_self_contained(body);
    });
    w.fake
        .with(|s| assert!(s.pushes.is_empty() && s.prs.is_empty()));
    assert_eq!(w.design.of_kind("intent").len(), 0);

    // The owner answers `retry`: Shape runs again, with the text as input.
    w.design.answer(ex[0], "retry", Some("keep it short"));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Shaped);
    let note = pack_file(&w.runs()[2], "30-owner-note.md").unwrap();
    assert!(note.contains("Given/When/Then") && note.contains("keep it short"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys17_a_commit_touching_other_paths_is_rejected() {
    let w = world().await;
    w.script(elsewhere());
    w.script(elsewhere());
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Exception);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(note.contains("src/lib.rs"), "{note}");
    w.fake
        .with(|s| assert!(s.pushes.is_empty() && s.prs.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys17_another_features_folder_is_rejected_too() {
    let w = world().await;
    let mut c = good();
    c.commits[0]
        .files
        .push("docs/features/33/feature.md".into());
    w.script(c);
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(note.contains("docs/features/33/feature.md"), "{note}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys17_a_failed_agent_run_reruns_once_then_raises_an_exception() {
    let w = world().await;
    w.script(StepScript::failed(FailReason::AgentError, "boom"));
    w.script(StepScript::failed(FailReason::AgentError, "boom again"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Exception);
    assert_eq!(w.runs().len(), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys20_send_back_reruns_shape_on_the_same_pr_with_the_note() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    let first = w.design.of_kind("intent");
    // What the draft on the branch says now.
    w.fake.with(|s| {
        s.files.insert(
            FEATURE_MD.into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });

    w.design
        .answer(first[0], "send back", Some("Also export as TSV"));
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);

    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Shaped);
    assert_eq!(f.pr_number, Some(101));
    assert_eq!(f.input, None);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    // Same branch, not the default one; the note and the previous result are
    // in the pack and the prompt.
    assert_eq!(runs[1].base_branch, "feature/3");
    assert_eq!(
        pack_file(&runs[1], "30-owner-note.md").unwrap(),
        "Also export as TSV"
    );
    assert!(
        pack_file(&runs[1], "20-previous-result.md")
            .unwrap()
            .contains("Then c")
    );
    assert!(runs[1].prompt.contains("Also export as TSV"));
    // A commit is added to the same branch, no new PR, no force.
    w.fake.with(|s| {
        assert_eq!(s.pushes.len(), 2);
        assert_eq!(
            (s.pushes[1].0.as_str(), s.pushes[1].2),
            ("feature/3", false)
        );
        assert_eq!(s.prs.len(), 1);
    });
    // One new intent item (the old one is answered).
    assert_eq!(w.design.of_kind("intent").len(), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys20_a_rejected_rerun_keeps_the_owners_note() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "send back", Some("Add a header row"));
    w.script(no_demo());
    w.script(good());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let note = pack_file(&w.runs()[2], "30-owner-note.md").unwrap();
    assert!(
        note.contains("Add a header row") && note.contains("rejected"),
        "{note}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys20_send_back_without_a_note_never_moves_the_feature() {
    // The Inbox store refuses it (b42 inbox tests); the lane refuses it too.
    let w = world().await;
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "send back", Some("  "));
    assert!(w.lane.tick(w.id).await.is_err());
    assert_eq!(w.feature().await.state().unwrap(), State::Shaped);
    assert_eq!(w.runs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys20_drop_closes_the_pr_and_the_issue() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Dropped);
    w.design.with(|d| assert_eq!(d.closed_prs.len(), 1));
    w.design.with(|d| assert_eq!(d.closed_prs[0].0, 101));
    w.fake.with(|s| assert_eq!(s.closed.len(), 1));
    w.fake.with(|s| assert_eq!(s.closed[0].0, ISSUE));
    w.db.drop().await;
}

#[tokio::test]
async fn sys19_approve_moves_the_feature_to_intent_ok() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "approve", None);
    // Approve moves to intent-ok; the Design step (F4, tests/design.rs) runs
    // next and ends at designed. One tick is the move itself.
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.feature().await.state().unwrap(), State::IntentOk);
    assert_eq!(w.runs().len(), 1);
    w.fake.with(|s| s.design.push_back(design_ok()));
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature().await.state().unwrap(), State::Designed);
    assert_eq!(w.runs().len(), 2);
    assert_eq!(w.design.of_kind("intent").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn bug425_an_answered_intent_item_keeps_its_case() {
    let w = world().await;
    // The row of the fake inbox's first item, there before the lane raises it.
    let row: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options) \
         values ('intent', 'feature #3', 't', 'b', '{approve,send back,drop}') returning id",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    assert_eq!(item, row);
    let expected = Class::Case(Classified {
        case: Case::Intent,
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
async fn sys26_two_touches_need_at_most_one_item_for_idea_to_intent_ok() {
    let w = world().await;
    w.fake.with(|s| s.design.push_back(design_ok()));
    w.script(good());
    w.drive().await;
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "approve", None);
    w.drive().await;
    w.design.with(|d| assert_eq!(d.items.len(), 1));
    w.db.drop().await;
}

#[tokio::test]
async fn ids_shape_reserves_str_and_sys_blocks_once_and_tells_the_playbook() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    // StR file absent: 1 to 10. system.md holds SYS-5: 6 to 15.
    let rows: Vec<(String, i32, i32)> = sqlx::query_as(
        "select kind, first, count from feature_ids where feature_id = $1 order by kind",
    )
    .bind(w.id)
    .fetch_all(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [("StR".into(), 1, 10), ("SYS".into(), 6, 10)],
        "reserved blocks"
    );
    let p = &w.runs()[0].prompt;
    assert!(
        p.contains("StR-1 to StR-10") && p.contains("SYS-6 to SYS-15"),
        "{p}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn ids_a_heading_outside_the_reserved_range_is_rejected_with_the_range() {
    let w = world().await;
    // SYS-5 is below the range 6 to 15, SYS-16 above it.
    for bad in ["### SYS-5 Export", "### SYS-16 Export"] {
        let mut c = good();
        c.commits[0]
            .added
            .insert("docs/requirements/system.md".into(), vec![bad.into()]);
        w.script(c);
    }
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.feature().await.state().unwrap(), State::Exception);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(
        note.contains("SYS-5") && note.contains("SYS-6 to SYS-15"),
        "{note}"
    );
    // The second rejection (SYS-16) is in the exception raised for the owner.
    w.design
        .with(|d| assert!(d.items[0].3.contains("SYS-16"), "{}", d.items[0].3));
    w.fake.with(|s| assert!(s.pushes.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn ids_a_rerun_keeps_the_block_and_a_second_feature_gets_the_next_one() {
    let w = world().await;
    w.script(no_demo());
    w.script(good());
    w.drive().await;
    // A second feature of the same repo, shaped while the first is open.
    let (repo_id,): (i64,) = sqlx::query_as("select repo_id from features where id = $1")
        .bind(w.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    store::insert_new(&w.db.pool, repo_id, 4, "Another", "x")
        .await
        .unwrap();
    let other = store::list(&w.db.pool).await.unwrap()[1].id;
    w.script(good());
    w.lane.tick(other).await.unwrap();
    let rows: Vec<(i64, String, i32)> =
        sqlx::query_as("select feature_id, kind, first from feature_ids order by feature_id, kind")
            .fetch_all(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            (w.id, "StR".into(), 1),
            (w.id, "SYS".into(), 6),
            (other, "StR".into(), 11),
            (other, "SYS".into(), 16),
        ]
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_shape_without_a_handoff_is_rejected_and_rerun_once_then_an_exception() {
    let w = world().await;
    w.script(good().without_handoff());
    w.script(good().without_handoff());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(w.runs().len(), 2);
    let note = pack_file(&w.runs()[1], "30-owner-note.md").unwrap();
    assert!(
        note.contains("rejected") && note.contains("docs/features/3/handoffs/shape.md"),
        "{note}"
    );
    w.fake
        .with(|s| assert!(s.pushes.is_empty() && s.prs.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_the_design_pr_opens_with_the_top_section_then_the_brief() {
    let w = world().await;
    w.script(good());
    w.drive().await;
    let body = w.fake.with(|s| s.prs[0].1.clone());
    assert!(body.starts_with("Design for #3.\n\n"), "{body}");
    assert!(body.contains("## Commits") && body.contains("### Shape #3: Export as CSV"));
    assert!(body.contains("## Handoff `docs/features/3/handoffs/shape.md`\n\n## State\n"));
    // The handoff is not one of the files Shape may not touch, and stays out of the intent.
    let text: String = sqlx::query_scalar("select handoff from features where id = $1")
        .bind(w.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert!(text.contains("## Assumptions"));
    // A send-back adds a commit to the same pull request and rebuilds its description.
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "send back", Some("more"));
    w.script(good());
    w.drive().await;
    let edits = w.fake.with(|s| s.pr_edits.clone());
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].0, 101);
    assert!(edits[0].1.starts_with("Design for #3.\n\n"));
    w.db.drop().await;
}
