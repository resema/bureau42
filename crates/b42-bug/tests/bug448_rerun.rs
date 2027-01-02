//! Bug #448: what `rerun` of main's CI does after the owner picked it: the old
//! result, a second red, a timeout, the drop and the call to the code host.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store::{self, Bug};
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ISSUE: i32 = 7;
/// `ci_timeout_minutes` of the repository below.
const CI_TIMEOUT: Duration = Duration::from_secs(5 * 60);

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    id: i64,
    /// Time the lane's clock has run ahead of its start.
    elapsed: Arc<Mutex<Duration>>,
}

/// CI of main, red on a test the fix did not touch.
fn red() -> CiStatus {
    ci_red(vec![failed_test("tests.test_other", "test_c")])
}

impl World {
    /// A bug whose fix is merged, main's CI red, and the Inbox item open.
    async fn red_main() -> World {
        let db = TestDb::migrated().await;
        let fake = Arc::new(Fake::default());
        fake.with(|s| {
            s.issues.push(Issue {
                number: ISSUE,
                title: "Zero discount gives -0.00".into(),
                body: "A discount equal to the subtotal prints -0.00.".into(),
            });
            s.main_suite = vec![passing("tests.test_other", "test_c")];
            s.config = Some("test = \"uv run pytest\"\nci_timeout_minutes = 5\n".into());
            s.reproduce.push_back(StepScript::ok(vec![commit(
                "Reproduce #7: Zero discount gives -0.00",
                &[(
                    "tests/test_model.py",
                    &["def test_zero_discount():", "    assert False"],
                )],
            )]));
            s.fix.push_back(StepScript::ok(vec![commit(
                "Fix #7: Zero discount gives -0.00",
                &[("src/invoice/model.py", &["    return abs(total)"])],
            )]));
            s.ci_for_pushes.push_back(ci_red(vec![failed_test(
                "tests.test_model",
                "test_zero_discount",
            )]));
            s.ci_for_pushes.push_back(ci_green());
            s.main_ci = red();
        });
        let (repo_id,): (i64,) = sqlx::query_as(
            "insert into repos (name, github) values ('demo', 'o/demo') returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let elapsed = Arc::new(Mutex::new(Duration::ZERO));
        let (start, e) = (Instant::now(), elapsed.clone());
        let lane = Lane::new(
            db.pool.clone(),
            Ports {
                forge: fake.clone(),
                code: fake.clone(),
                runner: fake.clone(),
                queue: fake.clone(),
                inbox: fake.clone(),
            },
        )
        .with_clock(Arc::new(move || start + *e.lock().unwrap()));
        lane.intake(repo_id).await.unwrap();
        let id = store::list(&db.pool).await.unwrap()[0].id;
        let w = World {
            db,
            fake,
            lane,
            id,
            elapsed,
        };
        assert_eq!(w.drive().await, Outcome::Waiting);
        assert_eq!(w.bug().await.state, "exception");
        assert_eq!(w.items(), 1);
        w
    }

    /// Tick until the bug waits or stops.
    async fn drive(&self) -> Outcome {
        for _ in 0..60 {
            let o = self.lane.tick(self.id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("bug does not come to rest");
    }

    /// Answer `rerun` to item `item` while main's CI shows `status`.
    async fn rerun(&self, item: i64, status: CiStatus) {
        self.fake.with(|f| {
            f.main_ci = status;
            f.answers.insert(item, "rerun".into());
        });
        assert_eq!(self.drive().await, Outcome::Waiting);
        assert_eq!(self.bug().await.state, "queued");
    }

    async fn bug(&self) -> Bug {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    fn advance(&self, by: Duration) {
        *self.elapsed.lock().unwrap() += by;
    }

    fn items(&self) -> usize {
        self.fake.with(|f| f.inbox.len())
    }

    /// Title and options of the newest Inbox item.
    fn item(&self) -> (String, Vec<String>) {
        self.fake.with(|f| {
            let (_, title, _, options) = f.inbox.last().unwrap();
            (title.clone(), options.clone())
        })
    }
}

#[tokio::test]
async fn bug448_rerun_restarts_ci_of_the_merge_commit() {
    let w = World::red_main().await;
    assert!(w.fake.with(|f| f.restarted.is_empty()));

    w.rerun(1, CiStatus::Pending).await;

    assert_eq!(w.fake.with(|f| f.restarted.clone()), ["mergesha"]);
    w.db.drop().await;
}

#[tokio::test]
async fn bug448_the_old_red_result_is_not_taken_as_the_rerun() {
    let w = World::red_main().await;

    // CI has not started again yet: main still shows the answered failure.
    w.rerun(1, red()).await;
    w.advance(CI_TIMEOUT - Duration::from_secs(1));
    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.bug().await.state, "queued");
    assert_eq!(w.items(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn bug448_a_second_red_after_a_rerun_offers_rerun_and_drop_again() {
    let w = World::red_main().await;
    w.rerun(1, CiStatus::Pending).await;

    // The same failure text, now the rerun's own result.
    w.fake.with(|f| f.main_ci = red());
    w.drive().await;

    assert_eq!(w.bug().await.state, "exception");
    assert_eq!(w.items(), 2);
    let (title, options) = w.item();
    assert_eq!(title, "Bug #7: CI red on main after the merge");
    assert_eq!(options, ["rerun", "drop"]);
    w.db.drop().await;
}

#[tokio::test]
async fn bug448_a_rerun_that_does_not_finish_offers_rerun_again() {
    let w = World::red_main().await;
    w.rerun(1, CiStatus::Pending).await;

    w.advance(CI_TIMEOUT);
    w.drive().await;

    assert_eq!(w.bug().await.state, "exception");
    assert_eq!(w.items(), 2);
    let (title, options) = w.item();
    assert_eq!(title, "Bug #7: CI did not finish on main");
    assert_eq!(options, ["rerun", "drop"]);

    w.rerun(2, CiStatus::Pending).await;
    assert_eq!(
        w.fake.with(|f| f.restarted.clone()),
        ["mergesha", "mergesha"]
    );
    w.db.drop().await;
}

#[tokio::test]
async fn bug448_dropping_after_a_timeout_says_ci_did_not_finish() {
    let w = World::red_main().await;
    w.rerun(1, CiStatus::Pending).await;
    w.advance(CI_TIMEOUT);
    w.drive().await;
    assert_eq!(w.items(), 2);

    w.fake.with(|f| f.answers.insert(2, "drop".into()));
    assert_eq!(w.drive().await, Outcome::Stopped);

    assert_eq!(
        w.bug().await.detail,
        "dropped: fix merged; dropped after CI on main did not finish"
    );
    w.db.drop().await;
}
