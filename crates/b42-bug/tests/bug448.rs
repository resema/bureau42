//! Bug #448: main is red after a fix's merge only on a test the fix did not
//! add or change. The fix is merged, so `drop` must not be the only way out.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store::{self, Bug};
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 7;

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    id: i64,
}

impl World {
    /// A bug whose fix is merged, with main's CI red on `test_c`, a test the
    /// fix did not touch, and the Inbox item about it open.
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
            s.config = Some("test = \"uv run pytest\"\n".into());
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
            s.main_ci = ci_red(vec![failed_test("tests.test_other", "test_c")]);
        });
        let (repo_id,): (i64,) = sqlx::query_as(
            "insert into repos (name, github) values ('demo', 'o/demo') returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let lane = Lane::new(
            db.pool.clone(),
            Ports {
                forge: fake.clone(),
                code: fake.clone(),
                runner: fake.clone(),
                queue: fake.clone(),
                inbox: fake.clone(),
            },
        );
        lane.intake(repo_id).await.unwrap();
        let id = store::list(&db.pool).await.unwrap()[0].id;
        let w = World { db, fake, lane, id };
        w.drive().await;
        let b = w.bug().await;
        assert_eq!(b.state, "exception", "{b:?}");
        assert_eq!(b.merge_sha.as_deref(), Some("mergesha"));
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

    async fn bug(&self) -> Bug {
        store::get(&self.db.pool, self.id).await.unwrap().unwrap()
    }

    /// The options of the one Inbox item.
    fn options(&self) -> Vec<String> {
        self.fake.with(|f| {
            let (_, _, _, options) = f.inbox.last().unwrap();
            options.iter().map(|o| o.to_string()).collect()
        })
    }

    fn answer(&self, option: &str) {
        self.fake.with(|f| f.answers.insert(1, option.into()));
    }
}

#[tokio::test]
async fn bug448_red_main_on_an_untouched_test_offers_a_rerun_and_ends_done_when_green() {
    let w = World::red_main().await;

    let options = w.options();
    let rerun = options
        .iter()
        .find(|o| *o == "rerun" || *o == "retry")
        .unwrap_or_else(|| panic!("no rerun of main's CI offered: {options:?}"));

    w.answer(rerun);
    w.fake.with(|f| f.main_ci = ci_green());
    w.drive().await;

    let b = w.bug().await;
    assert_eq!(b.state, "done", "{b:?}");
    w.fake.with(|f| {
        assert_eq!(f.closed.len(), 1);
        assert_eq!(f.runs.len(), 2, "no step runs again on a merged fix");
    });
    w.db.drop().await;
}

#[tokio::test]
async fn bug448_dropping_after_a_red_main_does_not_hide_that_the_fix_is_merged() {
    let w = World::red_main().await;

    w.answer("drop");
    w.drive().await;

    let b = w.bug().await;
    assert!(
        b.state == "done" || b.detail.contains("fix merged; dropped after a red main"),
        "{b:?}"
    );
    w.db.drop().await;
}
