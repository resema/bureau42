//! Bug #319: an accepted feature keeps its GitHub issue open.

mod common;

use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, ci_green, commit};
use b42_bug::ports::{Closed, Issue, IssueForge, RepoRef, TestCase, TestOutcome};
use b42_feature::Outcome;
use b42_feature::accept::{AcceptLane, Ports};
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use common::TestDb;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const ISSUE: i32 = 3;

/// The fake forge, which can be down, and counts the calls of `close`.
struct Forge {
    fake: Arc<Fake>,
    down: AtomicBool,
    closes: AtomicUsize,
}

impl Forge {
    fn up(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.down.load(Ordering::SeqCst), "GitHub is down");
        Ok(())
    }
}

#[async_trait]
impl IssueForge for Forge {
    async fn closed_as(&self, repo: &RepoRef, issue: i32) -> anyhow::Result<Option<Closed>> {
        self.up()?;
        self.fake.closed_as(repo, issue).await
    }
    async fn open_bugs(&self, repo: &RepoRef) -> anyhow::Result<Vec<Issue>> {
        self.fake.open_bugs(repo).await
    }
    async fn intake_bugs(&self, repo: &RepoRef) -> anyhow::Result<Vec<Issue>> {
        self.fake.intake_bugs(repo).await
    }
    async fn create_bug(&self, repo: &RepoRef, title: &str, body: &str) -> anyhow::Result<i32> {
        self.fake.create_bug(repo, title, body).await
    }
    async fn comment(&self, repo: &RepoRef, issue: i32, body: &str) -> anyhow::Result<()> {
        self.up()?;
        self.fake.comment(repo, issue, body).await
    }
    async fn close(&self, repo: &RepoRef, issue: i32, comment: &str) -> anyhow::Result<()> {
        self.closes.fetch_add(1, Ordering::SeqCst);
        self.up()?;
        self.fake.close(repo, issue, comment).await
    }
}

struct NoStories;

#[async_trait]
impl StoryStepper for NoStories {
    async fn tick(&self, _f: i64, _s: &str) -> anyhow::Result<Outcome> {
        Ok(Outcome::Stopped)
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    forge: Arc<Forge>,
    sched: Scheduler,
    repo_id: i64,
}

/// A `built` feature whose Accept run and CI will be green and whose pull request merges.
async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let forge = Arc::new(Forge {
        fake: fake.clone(),
        down: AtomicBool::new(false),
        closes: AtomicUsize::new(0),
    });
    let repo_id: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo_id, ISSUE, "Export as CSV", "A CSV.")
        .await
        .unwrap();
    sqlx::query("update features set state = 'built'")
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.ci_cases = Some(vec![TestCase {
            classname: "tests.acceptance.3.test_export".into(),
            name: "test_two_lines".into(),
            outcome: TestOutcome::Passed,
        }]);
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
        s.accept.push_back(StepScript::ok(vec![commit(
            "Accept 3: Export as CSV",
            &[("tests/acceptance/3/test_export.py", &["x"])],
        )]));
        s.ci_for_pushes.push_back(ci_green());
    });
    let ports = Ports {
        code: fake.clone(),
        runner: fake.clone(),
        queue: fake.clone(),
        inbox: design.clone(),
        host: design.clone(),
    };
    let lane = AcceptLane::new(db.pool.clone(), ports, forge.clone());
    let sched = Scheduler::new(
        db.pool.clone(),
        fake.clone(),
        design.clone(),
        Arc::new(NoStories),
        2.0,
    )
    .with_acceptor(Arc::new(lane));
    World {
        db,
        fake,
        forge,
        sched,
        repo_id,
    }
}

impl World {
    async fn pass(&self) {
        self.sched.run_repo(self.repo_id).await.unwrap();
        self.sched.idle().await;
    }

    async fn feature_state(&self) -> String {
        store::list(&self.db.pool).await.unwrap()[0].state.clone()
    }

    /// One comment, which closes the issue and names pull request and merge commit.
    fn assert_closed_once(&self) {
        let (closed, comments) = self.fake.with(|s| (s.closed.clone(), s.comments.clone()));
        assert_eq!(closed.len(), 1, "closed: {closed:?}");
        assert_eq!(closed[0].0, ISSUE);
        assert!(closed[0].1.contains("#101"), "{}", closed[0].1);
        assert!(closed[0].1.contains("mergesha"), "{}", closed[0].1);
        assert!(comments.is_empty(), "a second comment: {comments:?}");
    }
}

#[tokio::test]
async fn bug319_an_accepted_feature_closes_its_issue_once() {
    let w = world().await;
    w.pass().await;
    assert_eq!(w.feature_state().await, "accepted");
    w.assert_closed_once();
    w.pass().await;
    w.assert_closed_once();
    assert_eq!(w.forge.closes.load(Ordering::SeqCst), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn bug319_a_failed_close_is_tried_again_on_a_later_pass() {
    let w = world().await;
    w.forge.down.store(true, Ordering::SeqCst);
    w.pass().await;
    assert_eq!(w.feature_state().await, "accepted");
    assert!(w.fake.with(|s| s.closed.is_empty()));
    w.forge.down.store(false, Ordering::SeqCst);
    w.pass().await;
    w.assert_closed_once();
    let calls = w.forge.closes.load(Ordering::SeqCst);
    w.pass().await;
    w.assert_closed_once();
    assert_eq!(w.forge.closes.load(Ordering::SeqCst), calls);
    w.db.drop().await;
}
