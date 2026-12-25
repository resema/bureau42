//! The Check step before T1 and T2 (ADR-0011, SYS-31). The fake runner plays the agent: a
//! Check run is a script that writes `.b42/check.json` into a temporary work directory.

mod common;

use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::{FailReason, Step, StepRequest};
use b42_feature::check;
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const FEATURE_MD: &str = "docs/features/3/feature.md";
const FEATURE_TEXT: &str = "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n\
    The export may write to the daemon's database.\n";
const ADR: &str = "docs/arc42/09-decisions/ADR-0002-live-state.md";
const ADR_TEXT: &str = "# ADR-0002: Live state\n\nLive state never goes into git files.\n";
const PLAN_PATH: &str = "docs/features/3/stories.toml";
const PLAN: &str = "[[story]]\nid = \"writer\"\nn = 1\nbuilds = [\"SYS-5\"]\ntitle = \"CSV writer\"\nafter = []\n\
    paths = [\"src/export/**\"]\nspec = \"Write rows as CSV.\"\n";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    lane: FeatureLane,
    id: i64,
}

/// A feature of the design PR 101 in `state`, with the files a Check quotes.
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
    store::insert_new(&db.pool, repo_id, 3, "Export as CSV", "A CSV, see SYS-5.")
        .await
        .unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query(
        "update features set state = $2, pr_number = 101, detail = 'The intent.' where id = $1",
    )
    .bind(id)
    .bind(state)
    .execute(&db.pool)
    .await
    .unwrap();
    fake.with(|s| {
        s.files.insert(
            "docs/requirements/system.md".into(),
            "# System\n\n### SYS-5 The list\n\nTHE SYSTEM SHALL list things.\n".into(),
        );
        s.files.insert(FEATURE_MD.into(), FEATURE_TEXT.into());
        s.files.insert(ADR.into(), ADR_TEXT.into());
        s.files.insert(PLAN_PATH.into(), PLAN.into());
        s.pr_files = vec![FEATURE_MD.into(), PLAN_PATH.into()];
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
    async fn feature(&self) -> Feature {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    async fn state(&self) -> State {
        self.feature().await.state().unwrap()
    }

    async fn tick(&self) -> Outcome {
        self.lane.tick(self.id).await.unwrap()
    }

    fn checks(&self, json: &str) {
        self.fake
            .with(|s| s.check.push_back(StepScript::check(json)));
    }

    fn runs_of(&self, step: Step) -> Vec<StepRequest> {
        self.fake
            .with(|s| s.runs.iter().filter(|r| r.step == step).cloned().collect())
    }

    async fn rows(&self, stage: &str) -> Vec<check::Row> {
        check::rows(&self.db.pool, self.id, stage).await.unwrap()
    }

    /// The text of the one item of `kind`.
    fn item(&self, kind: &str) -> String {
        let ids = self.design.of_kind(kind);
        assert_eq!(ids.len(), 1, "items of kind {kind}");
        self.design.with(|d| d.items[ids[0] as usize - 1].3.clone())
    }
}

/// A finding whose quote is in the fake's files.
fn finding(step: &str, claim: &str, path: &str, quote: &str) -> String {
    format!(
        r#"{{"step":"{step}","kind":"adr","claim":"{claim}","fix":"Keep it out of the database.",
        "quote":{{"ref":"branch","path":"{path}","text":"{quote}"}}}}"#
    )
}

fn revise(findings: &[String]) -> String {
    format!(
        r#"{{"verdict":"revise","findings":[{}]}}"#,
        findings.join(",")
    )
}

const PASS: &str = r#"{"verdict":"pass","findings":[]}"#;

fn shape_again() -> StepScript {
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

fn cut_again() -> StepScript {
    StepScript::ok(vec![commit(
        "Cut #3: Export as CSV",
        &[(PLAN_PATH, &["[[story]]"])],
    )])
    .with_plan()
}

trait WithPlan {
    fn with_plan(self) -> Self;
}

impl WithPlan for StepScript {
    // The fake runner has no work dir for a Cut run; `check_cut` reads the file from the
    // commit's added lines then.
    fn with_plan(mut self) -> Self {
        let lines: Vec<String> = PLAN.lines().map(str::to_owned).collect();
        self.commits[0].added.insert(PLAN_PATH.into(), lines);
        self
    }
}

#[tokio::test]
async fn sys31_a_checked_proposal_raises_t1_with_checked_on_its_first_line() {
    let w = world("shaped").await;
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Shaped);
    let body = w.item("intent");
    assert_eq!(body.lines().next(), Some("Checked: no findings"));
    assert!(body.contains("The intent."));
    b42_inbox::assert_self_contained(&body);
    // One Check run, on the design branch, with the playbook and the pack of ADR-0011.
    let runs = w.runs_of(Step::Check);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].base_branch, "feature/3");
    assert!(runs[0].prompt.contains(".b42/check.json"));
    // The default branch is fetched as `origin/main`, for `git diff origin/main...HEAD` (SYS-44).
    assert_eq!(runs[0].merge_branch.as_deref(), Some("main"));
    let names: Vec<&str> = runs[0]
        .context_pack
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    for want in [
        "00-issue.md",
        "05-pr-files.md",
        "06-adr-index.md",
        "40-upcoming-work.md",
    ] {
        assert!(names.contains(&want), "{want} not in {names:?}");
    }
    let rows = w.rows("t1").await;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].round, rows[0].verdict.as_str()), (0, "pass"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_no_second_check_runs_for_the_same_head() {
    let w = world("shaped").await;
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.tick().await, Outcome::Waiting);
    // A crash after the check was saved and before the item was: the item is raised again from
    // the saved check, Check does not run again for the head.
    sqlx::query("update features set inbox_item_id = null where id = $1")
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs_of(Step::Check).len(), 1);
    assert_eq!(w.rows("t1").await.len(), 1);
    // A new commit is a new head: it is checked again.
    w.fake.with(|s| s.pr_head = "newhead".into());
    sqlx::query("update features set inbox_item_id = null where id = $1")
        .bind(w.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.tick().await;
    assert_eq!(w.runs_of(Step::Check).len(), 2);
    assert_eq!(w.rows("t1").await.len(), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_findings_without_a_verified_quote_are_dropped_and_do_not_stop_t1() {
    let w = world("shaped").await;
    let forged = finding(
        "shape",
        "Invented.",
        FEATURE_MD,
        "Nobody wrote this sentence.",
    );
    let missing = finding("shape", "No file.", "docs/zzz.md", "x");
    w.checks(&revise(&[forged, missing]));
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Shaped);
    assert_eq!(
        w.item("intent").lines().next(),
        Some("Checked: no findings")
    );
    assert_eq!(w.runs_of(Step::Check).len(), 1);
    assert!(w.runs_of(Step::Shape).is_empty());
    let row = &w.rows("t1").await[0];
    assert!(row.findings.is_empty() && row.open.is_empty());
    w.db.drop().await;
}

fn db_quote() -> String {
    finding(
        "shape",
        "The intent writes live state to a database.",
        FEATURE_MD,
        "The export may write to the daemon's database.",
    )
}

#[tokio::test]
async fn sys31_a_verified_finding_reruns_shape_once_and_what_is_left_goes_to_t1() {
    let w = world("shaped").await;
    let wrong = finding("shape", "Invented.", FEATURE_MD, "Nobody wrote this.");
    w.checks(&revise(&[db_quote(), wrong]));
    // Round 0: the verified finding sends the feature back to Shape; nothing is raised.
    assert_eq!(w.tick().await, Outcome::Advanced);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Idea);
    assert_eq!(f.inbox_item_id, None);
    assert!(w.design.of_kind("intent").is_empty());
    let input = f.input.unwrap();
    assert!(
        input.contains("The intent writes live state to a database."),
        "{input}"
    );
    assert!(
        input.contains("> The export may write to the daemon's database."),
        "{input}"
    );
    assert!(
        input.contains("Proposed fix: Keep it out of the database."),
        "{input}"
    );
    assert!(!input.contains("Invented."), "{input}");

    // Shape runs again on the same PR with the findings as its new input (SYS-9).
    w.fake.with(|s| s.shape.push_back(shape_again()));
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Shaped);
    let shape = w.runs_of(Step::Shape);
    assert_eq!(shape.len(), 1);
    assert!(shape[0].prompt.contains("This is a rerun"));
    assert!(
        shape[0]
            .context_pack
            .iter()
            .any(|(n, t)| n == "30-owner-note.md" && t.contains("live state to a database"))
    );

    // Round 1: Check runs again on the new head; the finding is still there, so it goes to T1
    // with its claim, quote and fix, and Shape does not run a second time.
    w.checks(&revise(&[db_quote()]));
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Shaped);
    assert_eq!(w.runs_of(Step::Check).len(), 2);
    assert_eq!(w.runs_of(Step::Shape).len(), 1);
    let body = w.item("intent");
    assert!(body.starts_with("Checked: 1 still open"), "{body}");
    for want in [
        "Check found, not fixed:",
        "The intent writes live state to a database.",
        "> The export may write to the daemon's database.",
        "Proposed fix: Keep it out of the database.",
        "approve: Design runs next",
    ] {
        assert!(body.contains(want), "missing {want:?} in:\n{body}");
    }
    b42_inbox::assert_self_contained(&body);
    let rows = w.rows("t1").await;
    assert_eq!(rows.iter().map(|r| r.round).collect::<Vec<_>>(), [0, 1]);
    assert_ne!(rows[0].head_sha, rows[1].head_sha);
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_findings_fixed_in_the_revise_round_are_counted_in_the_t1_item() {
    let w = world("shaped").await;
    w.checks(&revise(&[db_quote()]));
    w.tick().await;
    w.fake.with(|s| s.shape.push_back(shape_again()));
    w.tick().await;
    w.checks(PASS);
    assert_eq!(w.tick().await, Outcome::Waiting);
    let body = w.item("intent");
    assert_eq!(
        body.lines().next(),
        Some("Checked: 1 fixed in the revise round")
    );
    assert!(!body.contains("Check found, not fixed"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_a_send_back_is_checked_again_from_round_zero() {
    let w = world("shaped").await;
    w.checks(&revise(&[db_quote()]));
    w.tick().await;
    w.fake.with(|s| s.shape.push_back(shape_again()));
    w.tick().await;
    w.checks(&revise(&[db_quote()]));
    w.tick().await;
    // The owner sends it back: Shape adds a commit, the new head is a new draft, so a
    // verified finding again gets its one revise round.
    let item = w.design.of_kind("intent")[0];
    w.design.answer(item, "send back", Some("Shorter."));
    assert_eq!(w.tick().await, Outcome::Advanced);
    w.fake.with(|s| s.shape.push_back(shape_again()));
    w.tick().await;
    w.checks(&revise(&[db_quote()]));
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Idea);
    assert_eq!(w.rows("t1").await.last().unwrap().round, 0);
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_a_failed_check_is_rerun_once_then_t1_is_raised_saying_not_checked() {
    let w = world("shaped").await;
    w.fake.with(|s| {
        s.check.push_back(StepScript::failed(
            FailReason::Budget,
            "token budget of 2000000 used up",
        ));
        s.check.push_back(StepScript::failed(
            FailReason::Timeout,
            "the step ran longer than 1200 s",
        ));
    });
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Shaped);
    assert!(w.design.of_kind("exception").is_empty());
    let body = w.item("intent");
    assert!(
        body.starts_with("Not checked: the Check step timed out"),
        "{body}"
    );
    let runs = w.runs_of(Step::Check);
    assert_eq!(runs.len(), 2);
    // The rerun has new input (SYS-9): the reason the first run failed.
    assert!(runs[1].prompt.contains("This is a rerun"));
    assert!(runs[1].prompt.contains("over budget"));
    assert_ne!(runs[0].prompt, runs[1].prompt);
    let row = &w.rows("t1").await[0];
    assert_eq!(row.verdict, "failed");
    // The item is raised once and Check does not run again for this head.
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs_of(Step::Check).len(), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_bad_json_and_a_commit_are_failed_checks_and_the_rerun_can_succeed() {
    let w = world("shaped").await;
    w.checks("this is not json");
    assert_eq!(w.tick().await, Outcome::Waiting);
    let runs = w.runs_of(Step::Check);
    assert_eq!(runs.len(), 2);
    assert!(runs[1].prompt.contains("not a valid report"));
    // The rerun passed (the fake's default): the item says checked.
    assert_eq!(
        w.item("intent").lines().next(),
        Some("Checked: no findings")
    );
    w.db.drop().await;

    let w = world("shaped").await;
    let committed = || {
        let mut c = StepScript::check(PASS);
        c.commits = vec![commit("Oops", &[("src/lib.rs", &["x"])])];
        c
    };
    w.fake.with(|s| {
        s.check.push_back(committed());
        s.check.push_back(committed());
    });
    assert_eq!(w.tick().await, Outcome::Waiting);
    let body = w.item("intent");
    assert!(
        body.starts_with("Not checked: The Check run made 1 commit(s)"),
        "{body}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_a_check_run_that_cannot_be_started_does_not_raise_an_exception() {
    let w = world("shaped").await;
    // No work dir and no report at all: not checked, and the item is raised.
    w.fake.with(|s| {
        s.check.push_back(StepScript::ok(vec![]));
        s.check.push_back(StepScript::ok(vec![]));
    });
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert!(
        w.item("intent")
            .starts_with("Not checked: .b42/check.json is missing")
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_t2_passes_on_its_own_when_check_found_nothing() {
    let w = world("cut").await;
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::CutOk);
    assert!(w.design.of_kind("cut").is_empty());
    let rows = w.rows("t2").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].verdict, "pass");
    w.db.drop().await;
}

fn plan_finding() -> String {
    finding(
        "cut",
        "The writer story shares a path with another feature.",
        PLAN_PATH,
        "paths = [\\\"src/export/**\\\"]",
    )
}

#[tokio::test]
async fn sys31_open_findings_block_the_auto_pass_of_t2_and_are_shown_in_its_item() {
    let w = world("cut").await;
    w.checks(&revise(&[plan_finding()]));
    // Round 0: the finding names Cut, so Cut reruns once with it.
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Designed);
    assert!(w.feature().await.input.unwrap().contains("shares a path"));
    w.fake.with(|s| s.cut.push_back(cut_again()));
    assert_eq!(w.tick().await, Outcome::Advanced);
    assert_eq!(w.state().await, State::Cut);
    // Round 1: the finding is still open, so T2 does not pass on its own.
    w.checks(&revise(&[plan_finding()]));
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Cut);
    let body = w.item("cut");
    assert!(body.starts_with("Checked: 1 still open"), "{body}");
    assert!(
        body.contains("Why you are asked: the Check step left 1 finding(s) open"),
        "{body}"
    );
    assert!(body.contains("Check found, not fixed:"));
    assert!(body.contains("The writer story shares a path with another feature."));
    assert!(body.contains("> paths = [\"src/export/**\"]"), "{body}");
    b42_inbox::assert_self_contained(&body);
    assert_eq!(w.runs_of(Step::Check).len(), 2);
    assert_eq!(w.runs_of(Step::Cut).len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_a_finding_naming_design_reruns_design_before_cut() {
    let w = world("cut").await;
    let design = finding(
        "design",
        "The ADR contradicts the live-state rule.",
        ADR,
        "Live state never goes into git files.",
    );
    w.checks(&revise(&[plan_finding(), design]));
    assert_eq!(w.tick().await, Outcome::Advanced);
    // The earliest step named, Design, not Cut: `cut -> intent-ok`.
    assert_eq!(w.state().await, State::IntentOk);
    assert!(
        w.feature()
            .await
            .input
            .unwrap()
            .contains("contradicts the live-state rule")
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_t2_with_a_failed_check_is_raised_not_passed_and_says_so() {
    let w = world("cut").await;
    w.checks("garbage");
    w.checks("garbage");
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Cut);
    let body = w.item("cut");
    assert!(body.starts_with("Not checked:"), "{body}");
    assert!(body.contains("the Check step did not run"), "{body}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys31_the_upcoming_work_names_other_features_their_ids_files_and_stories() {
    let w = world("shaped").await;
    // Another feature in flight with a reserved block, a PR and a planned story.
    let (repo_id,): (i64,) = sqlx::query_as("select id from repos")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    store::insert_new(&w.db.pool, repo_id, 4, "Import CSV", "")
        .await
        .unwrap();
    let other: i64 = sqlx::query_scalar("select id from features where issue_number = 4")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    sqlx::query("update features set state = 'designed', pr_number = 102 where id = $1")
        .bind(other)
        .execute(&w.db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into feature_ids (feature_id, kind, first, count) values ($1, 'SYS', 40, 10)",
    )
    .bind(other)
    .execute(&w.db.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into stories (feature_id, story_id, position, title, paths, spec) \
         values ($1, 'reader', 0, 'CSV reader', '{src/import/**}', 'Read rows.')",
    )
    .bind(other)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.tick().await;
    let run = &w.runs_of(Step::Check)[0];
    let up = &run
        .context_pack
        .iter()
        .find(|(n, _)| n == "40-upcoming-work.md")
        .unwrap()
        .1;
    for want in [
        "Feature #4: Import CSV (designed)",
        "SYS-40 to SYS-49",
        "- docs/features/3/feature.md",
        "reader \"CSV reader\" (waiting): src/import/**",
    ] {
        assert!(up.contains(want), "missing {want:?} in:\n{up}");
    }
    // This feature itself is not in it.
    assert!(!up.contains("Feature #3"));
    w.db.drop().await;
}

#[tokio::test]
async fn sys38_a_held_plan_window_is_not_a_failed_check_and_the_feature_waits_unchanged() {
    let w = world("shaped").await;
    let before = w.feature().await;
    w.fake
        .with(|s| s.hold_runs = Some("waiting: plan window at 88 %".into()));

    let err = w.lane.tick(w.id).await.unwrap_err();
    assert!(
        err.downcast_ref::<b42_bug::ports::PlanWindowHeld>()
            .is_some(),
        "{err:#}"
    );

    let after = w.feature().await;
    assert_eq!(after.state, before.state);
    assert_eq!(after.detail, before.detail);
    assert!(w.rows("t1").await.is_empty(), "no saved Check, no reason");
    w.design
        .with(|d| assert!(d.items.is_empty(), "no Inbox item"));

    // The window frees: the next pass runs Check as if nothing happened.
    w.fake.with(|s| s.hold_runs = None);
    w.checks(&revise(&[]));
    assert_eq!(w.tick().await, Outcome::Waiting);
    assert_eq!(w.runs_of(Step::Check).len(), 1);
    w.db.drop().await;
}
