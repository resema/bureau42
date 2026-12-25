mod common;

use b42_bug::fakes::{Fake, StepScript, commit, merge_commit};
use b42_bug::ports::{FailReason, QueueEntryState, QueueState, Step, StepRequest};
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;
const PLAN_PATH: &str = "docs/features/3/stories.toml";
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

/// A feature in `cut-ok`: design PR 101 with a plan, and no `never:` path.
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
    sqlx::query("update features set state = 'cut-ok', pr_number = 101 where id = $1")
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
        self.fake.with(|f| f.rebase.push_back(s));
    }

    /// The queue's answers to the next entries, in order.
    fn queue(&self, outcomes: &[(QueueState, &str)]) {
        self.fake.with(|f| {
            for (state, detail) in outcomes {
                f.queue_outcomes.push_back(QueueEntryState {
                    state: *state,
                    detail: (*detail).into(),
                });
            }
        });
    }

    fn rebase_runs(&self) -> Vec<StepRequest> {
        self.runs()
            .into_iter()
            .filter(|r| r.step == Step::Rebase)
            .collect()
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

    async fn answer_exception(&self, option: &str) {
        let items = self.design.of_kind("exception");
        self.design.answer(*items.last().unwrap(), option, None);
    }
}

fn pack_file(run: &StepRequest, name: &str) -> Option<String> {
    run.context_pack
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c.clone())
}

const CONFLICT: &str = "conflict with main";

/// What a good Rebase leaves: one merge commit of the feature branch head and
/// the default branch head, whose diff against the default branch is the PR.
fn merge() -> StepScript {
    StepScript::ok(vec![merge_commit(
        "Merge origin/main into feature/3",
        &[
            ("docs/requirements/system.md", &["### SYS-9 Mine", "text"]),
            (ARC42, &["## Export"]),
            ("docs/features/3/feature.md", &["# Export as CSV"]),
        ],
        "main0",
    )])
}

fn bad_merge() -> StepScript {
    StepScript::ok(vec![merge_commit(
        "Merge",
        &[("docs/requirements/system.md", &["<<<<<<< HEAD", "x"])],
        "main0",
    )])
}

#[tokio::test]
async fn a_conflict_runs_rebase_pushes_requeues_and_the_merge_plans_the_feature() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT), (QueueState::Merged, "")]);
    w.script(merge());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.state().await, State::Planned);

    let runs = w.rebase_runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].base_branch, "feature/3");
    assert_eq!(runs[0].merge_branch.as_deref(), Some("main"));
    assert!(
        runs[0].prompt.contains("`origin/main`"),
        "{}",
        runs[0].prompt
    );
    assert!(!runs[0].prompt.contains("This is a rerun"));
    assert!(
        pack_file(&runs[0], "10-pr-files.md")
            .unwrap()
            .contains("- docs/arc42/05-building-blocks/export.md")
    );
    w.fake.with(|s| {
        // Pushed once, on top (no force), and queued twice: before and after.
        assert_eq!(s.pushes.len(), 1);
        assert_eq!(
            (s.pushes[0].0.as_str(), s.pushes[0].2),
            ("feature/3", false)
        );
        assert_eq!(s.enqueued, vec![(101, "feature/3".to_string()); 2]);
        assert!(
            s.comments
                .iter()
                .any(|(_, c)| c.contains("merged it into the branch of #101"))
        );
        assert!(s.inbox.is_empty());
    });
    assert_eq!(w.story_count().await, 2);
    w.db.drop().await;
}

#[tokio::test]
async fn the_rebase_clears_the_entry_and_marks_the_feature_until_the_next_entry() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT), (QueueState::Queued, "")]);
    w.script(merge());
    // enqueue, then the failed entry runs Rebase.
    w.lane.tick(w.id).await.unwrap();
    assert_eq!(w.feature().await.queue_entry_id, Some(1));
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    let f = w.feature().await;
    assert_eq!(
        (f.state().unwrap(), f.queue_entry_id, f.rebased),
        (State::CutOk, None, true)
    );
    // The next tick queues the same PR again.
    w.lane.tick(w.id).await.unwrap();
    assert_eq!(w.feature().await.queue_entry_id, Some(2));
    w.db.drop().await;
}

#[tokio::test]
async fn a_second_conflict_right_after_a_rebase_raises_the_exception() {
    let w = world().await;
    w.queue(&[
        (QueueState::Failed, CONFLICT),
        (QueueState::Failed, CONFLICT),
    ]);
    w.script(merge());
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("cut-ok"));
    assert!(f.detail.contains(CONFLICT), "{}", f.detail);
    assert_eq!(w.rebase_runs().len(), 1);
    w.fake.with(|s| assert_eq!(s.enqueued.len(), 2));
    assert_eq!(w.design.of_kind("exception").len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn the_exception_retry_gets_a_rebase_on_the_next_conflict() {
    let w = world().await;
    w.queue(&[
        (QueueState::Failed, CONFLICT),
        (QueueState::Failed, CONFLICT),
        (QueueState::Failed, CONFLICT),
        (QueueState::Merged, ""),
    ]);
    w.script(merge());
    w.script(merge());
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Exception);
    assert_eq!(w.rebase_runs().len(), 1);

    w.answer_exception("retry").await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.state().await, State::Planned);
    // The retry's conflict was rebased once more; four entries in all.
    assert_eq!(w.rebase_runs().len(), 2);
    w.fake.with(|s| assert_eq!(s.enqueued.len(), 4));
    // The retried run is told why the earlier one stopped.
    assert!(w.rebase_runs()[1].prompt.contains(CONFLICT));
    w.db.drop().await;
}

#[tokio::test]
async fn any_other_queue_failure_raises_the_exception_without_a_rebase() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, "checks failed")]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Exception);
    assert!(w.rebase_runs().is_empty());
    // A cancelled entry whose detail says conflict is not a conflict failure.
    let w2 = world().await;
    w2.queue(&[(QueueState::Cancelled, CONFLICT)]);
    assert_eq!(w2.drive().await, Outcome::Waiting);
    assert!(w2.rebase_runs().is_empty());
    w.db.drop().await;
    w2.db.drop().await;
}

#[tokio::test]
async fn a_rejected_merge_is_rerun_once_with_the_reason_then_an_exception_and_is_not_pushed() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT)]);
    w.script(bad_merge());
    w.script(StepScript::ok(vec![commit("not a merge", &[])]));
    assert_eq!(w.drive().await, Outcome::Waiting);
    let f = w.feature().await;
    assert_eq!(f.state().unwrap(), State::Exception);
    assert_eq!(f.resume_state.as_deref(), Some("cut-ok"));
    assert!(f.detail.contains("not a merge commit"), "{}", f.detail);
    let runs = w.rebase_runs();
    assert_eq!(runs.len(), 2);
    assert!(
        runs[1].prompt.contains("Conflict markers"),
        "{}",
        runs[1].prompt
    );
    w.fake.with(|s| assert!(s.pushes.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn a_rejected_merge_that_is_fixed_on_the_rerun_goes_on() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT), (QueueState::Merged, "")]);
    w.script(bad_merge());
    w.script(merge());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.rebase_runs().len(), 2);
    assert_eq!(w.state().await, State::Planned);
    w.db.drop().await;
}

#[tokio::test]
async fn a_failed_rebase_run_reruns_once_then_raises_an_exception() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT)]);
    w.script(StepScript::failed(FailReason::AgentError, "boom"));
    w.script(StepScript::failed(FailReason::AgentError, "boom again"));
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.state().await, State::Exception);
    assert_eq!(w.rebase_runs().len(), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn the_rebase_migration_lets_the_step_in() {
    let w = world().await;
    sqlx::query(
        "insert into step_runs (feature_id, step, input_hash, status, model) \
         values ($1, 'rebase', 'h1', 'running', 'm')",
    )
    .bind(w.id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.db.drop().await;
}

#[tokio::test]
async fn sys32_rebase_without_a_handoff_is_rejected_and_a_good_one_rebuilds_the_brief() {
    let w = world().await;
    w.queue(&[(QueueState::Failed, CONFLICT), (QueueState::Merged, "")]);
    w.script(merge().without_handoff());
    w.script(merge());
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.state().await, State::Planned);
    let runs = w.rebase_runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs[0].handoff.as_deref(),
        Some("docs/features/3/handoffs/rebase.md")
    );
    // The rerun prompt carries the reason.
    assert!(
        runs[1].prompt.contains("This is a rerun") && runs[1].prompt.contains("was rejected"),
        "{}",
        runs[1].prompt
    );
    w.fake.with(|s| {
        assert_eq!(s.pr_edits.len(), 1);
        assert!(
            s.pr_edits[0]
                .1
                .contains("## Handoff `docs/features/3/handoffs/rebase.md`")
        );
    });
    w.db.drop().await;
}
