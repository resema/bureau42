//! G4 B5 (SYS-53, SYS-54): the monitor against a fake forge and clock.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, ci_green, ci_red, failed_test};
use b42_bug::ports::{CiStatus, Issue, RepoRef, TestCase, TestOutcome};
use b42_feature::milestone::{self, Change};
use b42_feature::monitor::{self, DAILY_SECS, MainWatch, Monitor};
use common::TestDb;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const CLASS: &str = "tests.acceptance.3.test_export";

#[derive(Default)]
struct Watch {
    head: Mutex<String>,
    reruns: Mutex<Vec<String>>,
    refuse: Mutex<Option<String>>,
    fake: Arc<Fake>,
}

#[async_trait]
impl MainWatch for Watch {
    async fn head_sha(&self, _repo: &RepoRef) -> Result<String> {
        Ok(self.head.lock().unwrap().clone())
    }

    async fn rerun_ci(&self, _repo: &RepoRef, sha: &str) -> Result<Result<(), String>> {
        if let Some(why) = self.refuse.lock().unwrap().clone() {
            return Ok(Err(why));
        }
        self.reruns.lock().unwrap().push(sha.into());
        Ok(Ok(()))
    }

    /// The new issue is open on the fake forge, as on GitHub.
    async fn create_bug(&self, _repo: &RepoRef, title: &str, body: &str) -> Result<i32> {
        Ok(self.fake.with(|s| {
            let number = 60 + (s.issues.len() + s.closed.len()) as i32;
            s.issues.push(Issue {
                number,
                title: title.into(),
                body: body.into(),
            });
            number
        }))
    }
}

struct World {
    db: TestDb,
    watch: Arc<Watch>,
    clock: Arc<AtomicI64>,
    monitor: Monitor,
    repo_id: i64,
    milestone: i64,
}

impl World {
    /// One feature, `accepted` (or `state`), in a milestone, and a green head.
    async fn new(state: &str) -> World {
        let db = TestDb::migrated().await;
        let (repo_id,): (i64,) = sqlx::query_as(
            "insert into repos (name, github) values ('demo', 'o/demo') returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let milestone = milestone::create(&db.pool, "M", "it works").await.unwrap();
        sqlx::query(
            "insert into features (repo_id, issue_number, title, body, state, milestone_id) \
             values ($1, 3, 'Export', '', $2, $3)",
        )
        .bind(repo_id)
        .bind(state)
        .bind(milestone)
        .execute(&db.pool)
        .await
        .unwrap();
        let watch = Arc::new(Watch::default());
        *watch.head.lock().unwrap() = "aaaaaaa1".into();
        watch.fake.with(|s| s.ci_cases = Some(vec![passed()]));
        let clock = Arc::new(AtomicI64::new(1_000_000));
        let monitor = monitor(&db, &watch, &clock);
        World {
            db,
            watch,
            clock,
            monitor,
            repo_id,
            milestone,
        }
    }

    async fn pass(&self) -> Option<String> {
        self.monitor.repo_pass(self.repo_id).await.unwrap()
    }

    fn merge(&self, head: &str, ci: CiStatus) {
        *self.watch.head.lock().unwrap() = head.into();
        self.watch.fake.with(|s| s.main_ci = ci);
    }

    fn later(&self, secs: i64) {
        self.clock.fetch_add(secs, Ordering::SeqCst);
    }

    fn bugs(&self) -> Vec<Issue> {
        self.watch.fake.with(|s| s.issues.clone())
    }

    async fn milestones(&self) -> Vec<(i64, Change)> {
        milestone::pass(&self.db.pool, self.watch.fake.as_ref())
            .await
            .unwrap()
    }
}

fn monitor(db: &TestDb, watch: &Arc<Watch>, clock: &Arc<AtomicI64>) -> Monitor {
    let clock = clock.clone();
    Monitor::new(
        db.pool.clone(),
        watch.fake.clone(),
        watch.fake.clone(),
        watch.clone(),
    )
    .with_clock(Arc::new(move || clock.load(Ordering::SeqCst)))
}

fn passed() -> TestCase {
    TestCase {
        classname: CLASS.into(),
        name: "test_two_lines".into(),
        outcome: TestOutcome::Passed,
    }
}

fn red() -> CiStatus {
    ci_red(vec![failed_test(CLASS, "test_two_lines")])
}

#[tokio::test]
async fn sys54_a_red_merge_opens_one_bug_and_the_fix_closes_the_milestone_again() {
    let w = World::new("accepted").await;
    assert_eq!(w.pass().await.unwrap(), "demo: main aaaaaaa green");
    assert_eq!(w.milestones().await, [(w.milestone, Change::Closed)]);

    w.merge("bbbbbbb2", red());
    let line = w.pass().await.unwrap();
    assert_eq!(line, "demo: main bbbbbbb red on acceptance tests, bug #60");
    let bugs = w.bugs();
    assert_eq!(bugs.len(), 1);
    assert!(bugs[0].title.contains("feature #3 \"Export\""), "{bugs:?}");
    assert!(bugs[0].body.contains(
        "<!-- b42:acceptance feature=3 test=tests/acceptance/3/test_export.py::test_two_lines -->"
    ));
    assert_eq!(w.milestones().await, [(w.milestone, Change::Reopened)]);

    // The same red a day later, after a restart, and at a newer commit: no second bug.
    w.later(DAILY_SECS);
    w.pass().await;
    assert_eq!(*w.watch.reruns.lock().unwrap(), ["bbbbbbb2"]);
    w.later(60);
    monitor(&w.db, &w.watch, &w.clock)
        .repo_pass(w.repo_id)
        .await
        .unwrap();
    w.merge("ccccccc3", red());
    w.pass().await;
    assert_eq!(w.bugs().len(), 1);

    // The fix merges, the bug lane closes the issue, main is green.
    w.watch.fake.with(|s| {
        let i = s.issues.pop().unwrap();
        s.closed.push((i.number, "fixed".into()));
    });
    w.merge("ddddddd4", ci_green());
    w.pass().await;
    assert_eq!(w.milestones().await, [(w.milestone, Change::Closed)]);
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_an_open_bug_with_the_marker_is_taken_over() {
    let w = World::new("accepted").await;
    w.watch.fake.with(|s| {
        s.issues.push(Issue {
            number: 41,
            title: "t".into(),
            body: b42_bug::policy::acceptance_marker(
                3,
                "tests/acceptance/3/test_export.py::test_two_lines",
            ),
        })
    });
    w.merge("bbbbbbb2", red());
    w.pass().await;
    assert_eq!(w.bugs().len(), 1);
    assert!(
        milestone::monitor_bug_open(&w.db.pool, w.milestone)
            .await
            .unwrap()
    );
    w.db.drop().await;
}

/// The owner, 2026-12-25: a red `main` right after the Accept merge is a bug.
#[tokio::test]
async fn sys54_a_built_feature_whose_merged_acceptance_test_is_red_gets_a_bug() {
    let w = World::new("built").await;
    w.merge("bbbbbbb2", red());
    w.pass().await;
    assert_eq!(w.bugs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys54_red_without_a_red_acceptance_test_opens_nothing() {
    let w = World::new("accepted").await;
    w.merge(
        "bbbbbbb2",
        ci_red(vec![failed_test("tests.test_model", "test_x")]),
    );
    let line = w.pass().await.unwrap();
    assert!(line.contains("no bug opened"), "{line}");
    assert!(w.bugs().is_empty());
    assert!(w.watch.fake.with(|s| s.inbox.is_empty()));
    assert_eq!(w.pass().await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn sys53_a_commit_is_read_once_and_the_daily_run_comes_once() {
    let w = World::new("accepted").await;
    w.merge("aaaaaaa1", CiStatus::Pending);
    assert!(w.pass().await.unwrap().ends_with("waits for CI"));
    w.merge("aaaaaaa1", ci_green());
    w.pass().await;
    // Read once: a later red of the same commit is not seen until a run is asked for.
    w.watch.fake.with(|s| s.main_ci = red());
    w.later(DAILY_SECS - 1);
    assert_eq!(w.pass().await, None);
    assert!(w.watch.reruns.lock().unwrap().is_empty());

    // After a week of downtime: one run, not seven.
    w.later(7 * DAILY_SECS);
    for _ in 0..3 {
        w.pass().await;
    }
    assert_eq!(*w.watch.reruns.lock().unwrap(), ["aaaaaaa1"]);
    assert!(w.bugs().is_empty(), "the old result may still show");
    w.later(60);
    w.pass().await;
    assert_eq!(w.bugs().len(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys53_a_run_that_cannot_start_or_shows_no_test_is_said() {
    let w = World::new("accepted").await;
    w.watch.fake.with(|s| s.ci_cases = None);
    let line = w.pass().await.unwrap();
    assert!(line.contains("the tests cannot be seen"), "{line}");
    *w.watch.refuse.lock().unwrap() = Some("older than 30 days".into());
    assert_eq!(monitor::run_now(&w.db.pool).await.unwrap(), 1);
    assert_eq!(
        w.pass().await.unwrap(),
        "demo: daily run could not start: older than 30 days"
    );
    // Not asked again before tomorrow.
    assert_eq!(w.pass().await, None);
    assert_eq!(
        monitor::status(&w.db.pool).await.unwrap(),
        ["demo: daily run could not start: older than 30 days"]
    );
    w.db.drop().await;
}
