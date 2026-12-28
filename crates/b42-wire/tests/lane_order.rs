//! Story `lane-order` of F149 (arc42 06 "The lane takes the next feature",
//! ADR-0030): the feature lane ticks no `idea` that has not started and claims
//! the first of `next` while fewer features than `feature_cap` are in `now`.

mod common;

use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript};
use b42_bug::ports::*;
use b42_feature::fakes::FakeDesign;
use b42_feature::{FeatureLane, Ports, roadmap, store};
use b42_wire::features::run_lane;
use common::TestDb;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a Shape run of the fake runner does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    /// The run takes place.
    Runs,
    /// The plan window holds the run (SYS-38).
    Held,
    /// An error before any run is recorded, as when GitHub is down.
    FailsBeforeRun,
    /// An error after the run is recorded in `step_runs`.
    FailsAfterRun,
}

/// Notes every feature whose Shape run was asked for, then does as `start`
/// says.
struct Runner {
    fake: Arc<Fake>,
    pool: sqlx::PgPool,
    start: Mutex<Start>,
    asked: Mutex<Vec<i64>>,
}

#[async_trait]
impl StepRunner for Runner {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        if req.step != Step::Shape {
            return self.fake.run(req).await;
        }
        self.asked.lock().unwrap().push(req.bug_id);
        let start = *self.start.lock().unwrap();
        match start {
            Start::Runs => self.fake.run(req).await,
            Start::Held => Err(PlanWindowHeld("held".into()).into()),
            Start::FailsBeforeRun => Err(anyhow::anyhow!("GitHub is down")),
            Start::FailsAfterRun => {
                sqlx::query(
                    "insert into step_runs (feature_id, step, input_hash, status) \
                     values ($1, 'shape', 'h', 'running')",
                )
                .bind(req.bug_id)
                .execute(&self.pool)
                .await?;
                Err(anyhow::anyhow!("the run broke off"))
            }
        }
    }
}

/// The fake code host, except that `bureau42.toml` cannot be read while
/// `unreadable` is set.
struct Host {
    fake: Arc<Fake>,
    unreadable: AtomicBool,
}

#[async_trait]
impl CodeHost for Host {
    async fn read_file(
        &self,
        repo: &RepoRef,
        git_ref: &str,
        path: &str,
    ) -> anyhow::Result<Option<String>> {
        if path == "bureau42.toml" && self.unreadable.load(Ordering::SeqCst) {
            anyhow::bail!("cannot read bureau42.toml");
        }
        self.fake.read_file(repo, git_ref, path).await
    }

    async fn list_dir(&self, r: &RepoRef, git_ref: &str, dir: &str) -> anyhow::Result<Vec<String>> {
        self.fake.list_dir(r, git_ref, dir).await
    }

    async fn push_branch(
        &self,
        r: &RepoRef,
        dir: &Path,
        branch: &str,
        force: bool,
    ) -> anyhow::Result<String> {
        self.fake.push_branch(r, dir, branch, force).await
    }

    async fn pr_files(&self, r: &RepoRef, pr: i32) -> anyhow::Result<Vec<String>> {
        self.fake.pr_files(r, pr).await
    }

    async fn pr_head_sha(&self, r: &RepoRef, pr: i32) -> anyhow::Result<String> {
        self.fake.pr_head_sha(r, pr).await
    }

    async fn main_head(&self, r: &RepoRef) -> anyhow::Result<String> {
        self.fake.main_head(r).await
    }

    async fn ci_status(&self, r: &RepoRef, sha: &str) -> anyhow::Result<CiStatus> {
        self.fake.ci_status(r, sha).await
    }

    async fn ci_tests(
        &self,
        r: &RepoRef,
        sha: &str,
    ) -> anyhow::Result<Result<Vec<TestCase>, String>> {
        self.fake.ci_tests(r, sha).await
    }

    async fn test_report(&self, r: &RepoRef, sha: &str) -> anyhow::Result<Report> {
        self.fake.test_report(r, sha).await
    }

    async fn parent_sha(&self, r: &RepoRef, sha: &str) -> anyhow::Result<String> {
        self.fake.parent_sha(r, sha).await
    }

    async fn open_pr(
        &self,
        r: &RepoRef,
        branch: &str,
        title: &str,
        body: &str,
    ) -> anyhow::Result<i32> {
        self.fake.open_pr(r, branch, title, body).await
    }

    async fn edit_pr_body(&self, r: &RepoRef, pr: i32, body: &str) -> anyhow::Result<()> {
        self.fake.edit_pr_body(r, pr, body).await
    }

    async fn branch_commits(&self, r: &RepoRef, branch: &str) -> anyhow::Result<Vec<BranchCommit>> {
        self.fake.branch_commits(r, branch).await
    }

    async fn pr_merge_sha(&self, r: &RepoRef, pr: i32) -> anyhow::Result<Option<String>> {
        self.fake.pr_merge_sha(r, pr).await
    }

    async fn main_ci_status(&self, r: &RepoRef, sha: &str) -> anyhow::Result<CiStatus> {
        self.fake.main_ci_status(r, sha).await
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    host: Arc<Host>,
    runner: Arc<Runner>,
    lane: FeatureLane,
    repo: i64,
}

/// One repository; `config` is its `bureau42.toml`. A Shape run that takes
/// place ends over budget: it needs no commit, and the feature stays in `now`.
async fn world(config: Option<&str>) -> World {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/demo").await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.config = config.map(str::to_owned);
        for _ in 0..8 {
            s.shape
                .push_back(StepScript::failed(FailReason::Budget, "over budget"));
        }
    });
    let design = Arc::new(FakeDesign::default());
    let host = Arc::new(Host {
        fake: fake.clone(),
        unreadable: AtomicBool::new(false),
    });
    let runner = Arc::new(Runner {
        fake: fake.clone(),
        pool: db.pool.clone(),
        start: Mutex::new(Start::Runs),
        asked: Mutex::default(),
    });
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: host.clone(),
            runner: runner.clone(),
            inbox: design.clone(),
            host: design,
            queue: fake.clone(),
        },
    );
    World {
        db,
        fake,
        host,
        runner,
        lane,
        repo,
    }
}

impl World {
    /// Record a feature of `repo` as intake does: an `idea` in `later`.
    async fn idea_of(&self, repo: i64, issue: i32) -> i64 {
        store::insert_new(&self.db.pool, repo, issue, "t", "b")
            .await
            .unwrap();
        sqlx::query_scalar("select id from features where repo_id = $1 and issue_number = $2")
            .bind(repo)
            .bind(issue)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn idea(&self, issue: i32) -> i64 {
        self.idea_of(self.repo, issue).await
    }

    /// An `idea` at the end of `next`.
    async fn released(&self, issue: i32) -> i64 {
        let id = self.idea(issue).await;
        roadmap::release(&self.db.pool, id).await.unwrap();
        id
    }

    /// A feature that has started and is in `state`.
    async fn started_of(&self, repo: i64, issue: i32, state: &str) -> i64 {
        let id = self.idea_of(repo, issue).await;
        self.set_state(id, state).await;
        id
    }

    async fn started(&self, issue: i32, state: &str) -> i64 {
        self.started_of(self.repo, issue, state).await
    }

    async fn set_state(&self, id: i64, state: &str) {
        sqlx::query("update features set state = $2, started_at = now() where id = $1")
            .bind(id)
            .bind(state)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn run(&self) {
        tokio::time::timeout(
            Duration::from_secs(30),
            run_lane(&self.db.pool, &self.lane, self.repo),
        )
        .await
        .expect("the lane run ends")
        .unwrap();
    }

    /// The features a Shape run was asked for, in order.
    fn asked(&self) -> Vec<i64> {
        self.runner.asked.lock().unwrap().clone()
    }

    /// The features that got a Shape run, in order.
    fn shaped(&self) -> Vec<i64> {
        self.fake.with(|f| {
            f.runs
                .iter()
                .filter(|r| r.step == Step::Shape)
                .map(|r| r.bug_id)
                .collect()
        })
    }

    async fn has_started(&self, id: i64) -> bool {
        sqlx::query_scalar("select started_at is not null from features where id = $1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn place(&self, id: i64) -> Option<i64> {
        roadmap::place(&self.db.pool, id).await.unwrap()
    }
}

#[tokio::test]
async fn an_unreleased_feature_gets_no_shape_run() {
    let w = world(None).await;
    let id = w.idea(24).await;
    w.run().await;
    w.run().await;
    assert_eq!(w.asked(), Vec::<i64>::new());
    assert!(!w.has_started(id).await);
    assert_eq!(w.place(id).await, None, "it stays in later");
    w.db.drop().await;
}

#[tokio::test]
async fn a_released_feature_is_claimed_and_gets_a_shape_run() {
    let w = world(None).await;
    let waiting = w.idea(23).await;
    let id = w.released(24).await;
    w.run().await;
    assert_eq!(w.shaped(), [id]);
    assert!(w.has_started(id).await);
    assert!(!w.has_started(waiting).await);
    w.db.drop().await;
}

#[tokio::test]
async fn by_default_two_features_of_next_start_and_the_third_waits() {
    let w = world(None).await;
    let a = w.released(24).await;
    let b = w.released(25).await;
    let c = w.released(26).await;
    w.run().await;
    w.run().await;
    assert_eq!(w.shaped(), [a, b]);
    assert!(w.has_started(a).await && w.has_started(b).await);
    assert!(!w.has_started(c).await);
    assert_eq!(w.place(c).await, Some(1));
    w.db.drop().await;
}

#[tokio::test]
async fn with_two_in_now_none_is_claimed() {
    let w = world(None).await;
    w.started(21, "built").await;
    // Sent back at T1: an `idea` that has started is still ticked.
    let sent_back = w.started(22, "idea").await;
    let next = w.released(24).await;
    w.run().await;
    assert_eq!(w.shaped(), [sent_back]);
    assert!(!w.has_started(next).await);
    assert_eq!(w.place(next).await, Some(1));
    w.db.drop().await;
}

#[tokio::test]
async fn accepted_dropped_and_other_repositories_features_take_no_place_of_the_cap() {
    let w = world(Some("feature_cap = 1\n")).await;
    w.started(20, "accepted").await;
    w.started(21, "dropped").await;
    let other = w.db.repo("other", "o/other").await;
    w.started_of(other, 1, "planned").await;
    w.started_of(other, 2, "planned").await;
    let next = w.released(24).await;
    w.run().await;
    assert_eq!(w.shaped(), [next]);
    assert!(w.has_started(next).await);
    w.db.drop().await;
}

#[tokio::test]
async fn feature_cap_of_bureau42_toml_sets_how_many_are_in_now() {
    let one = world(Some("feature_cap = 1\n")).await;
    let a = one.released(24).await;
    let b = one.released(25).await;
    one.run().await;
    assert_eq!(one.shaped(), [a], "cap 1");
    assert!(!one.has_started(b).await);
    one.db.drop().await;

    let three = world(Some("feature_cap = 3\n")).await;
    three.started(21, "planned").await;
    three.started(22, "building").await;
    let a = three.released(24).await;
    let b = three.released(25).await;
    three.run().await;
    assert_eq!(three.shaped(), [a], "cap 3, two in now already");
    assert!(!three.has_started(b).await);
    three.db.drop().await;
}

#[tokio::test]
async fn f25_moved_before_f24_starts_first_when_a_place_gets_free() {
    let w = world(None).await;
    let first = w.started(21, "planned").await;
    w.started(22, "building").await;
    let f24 = w.released(24).await;
    let f25 = w.released(25).await;
    roadmap::earlier(&w.db.pool, f25).await.unwrap();
    w.run().await;
    assert_eq!(w.asked(), Vec::<i64>::new(), "no place is free");

    w.set_state(first, "accepted").await;
    w.run().await;
    assert_eq!(w.shaped(), [f25]);
    assert!(w.has_started(f25).await);
    assert!(!w.has_started(f24).await);
    assert_eq!(w.place(f24).await, Some(1), "F24 stays in next");
    w.db.drop().await;
}

#[tokio::test]
async fn a_parked_feature_does_not_start() {
    let w = world(None).await;
    let parked = w.released(24).await;
    let other = w.released(25).await;
    roadmap::park(&w.db.pool, parked).await.unwrap();
    w.run().await;
    w.run().await;
    assert_eq!(w.shaped(), [other]);
    assert!(!w.has_started(parked).await);
    assert_eq!(w.place(parked).await, None);
    w.db.drop().await;
}

/// The first of `next` fails before its Shape run as `start` says: the claim
/// is undone, the lane run ends, and the next run tries the same feature.
async fn a_failed_start_is_undone(start: Start) {
    let w = world(None).await;
    let f24 = w.released(24).await;
    let f25 = w.released(25).await;
    roadmap::earlier(&w.db.pool, f25).await.unwrap();
    *w.runner.start.lock().unwrap() = start;

    w.run().await;
    assert_eq!(w.asked(), [f25], "no other feature is claimed");
    assert!(!w.has_started(f25).await, "the claim is undone");
    assert!(!w.has_started(f24).await);
    assert_eq!(w.place(f25).await, Some(1), "it has its place again");
    assert_eq!(w.place(f24).await, Some(2));

    w.run().await;
    assert_eq!(w.asked(), [f25, f25], "the next run tries it again");
    assert!(!w.has_started(f25).await);
    assert_eq!(w.place(f25).await, Some(1));
    w.db.drop().await;
}

#[tokio::test]
async fn a_first_of_next_that_fails_before_its_shape_run_gets_its_place_again() {
    a_failed_start_is_undone(Start::FailsBeforeRun).await;
}

#[tokio::test]
async fn a_first_of_next_held_by_the_plan_window_gets_its_place_again() {
    a_failed_start_is_undone(Start::Held).await;
}

#[tokio::test]
async fn a_start_that_fails_after_its_shape_run_stays_claimed() {
    let w = world(Some("feature_cap = 1\n")).await;
    let f24 = w.released(24).await;
    let f25 = w.released(25).await;
    *w.runner.start.lock().unwrap() = Start::FailsAfterRun;
    w.run().await;
    assert!(w.has_started(f24).await, "it has a Shape run");
    assert_eq!(w.place(f24).await, None);
    assert!(!w.has_started(f25).await);
    assert_eq!(w.place(f25).await, Some(1));
    w.db.drop().await;
}

/// Nothing is claimed, while a feature that has started is still ticked.
async fn claims_nothing(w: World) {
    let sent_back = w.started(22, "idea").await;
    let next = w.released(24).await;
    w.run().await;
    assert_eq!(w.shaped(), [sent_back]);
    assert!(!w.has_started(next).await);
    assert_eq!(w.place(next).await, Some(1));
    w.db.drop().await;
}

#[tokio::test]
async fn an_invalid_bureau42_toml_claims_nothing() {
    for config in ["feature_cap = 0\n", "not toml [\n"] {
        claims_nothing(world(Some(config)).await).await;
    }
}

#[tokio::test]
async fn an_unreadable_bureau42_toml_claims_nothing() {
    let w = world(None).await;
    w.host.unreadable.store(true, Ordering::SeqCst);
    claims_nothing(w).await;
}
