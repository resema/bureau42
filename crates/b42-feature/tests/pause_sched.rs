//! The story scheduler gives no slot while bureau42 is paused (#234, SYS-171).
//! A fake stepper plays B2's story lane: a tick of a `ready` story is its Test run.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::Fake;
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use b42_store::pause;
use common::TestDb;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

struct FakeStepper {
    pool: PgPool,
    ticks: Mutex<Vec<String>>,
    /// The state the run of a `ready` story ends in.
    run_to: Mutex<&'static str>,
    /// When set, a tick of this story waits until the test lets it go on.
    gate: Mutex<Option<(&'static str, Arc<Semaphore>)>>,
}

impl FakeStepper {
    fn ticks_of(&self, story: &str) -> usize {
        self.ticks
            .lock()
            .unwrap()
            .iter()
            .filter(|s| *s == story)
            .count()
    }
}

#[async_trait]
impl StoryStepper for FakeStepper {
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        self.ticks.lock().unwrap().push(story_id.to_owned());
        let gate = self.gate.lock().unwrap().clone();
        if let Some((_, gate)) = gate.filter(|(s, _)| *s == story_id) {
            gate.acquire().await?.forget();
        }
        let run_to = *self.run_to.lock().unwrap();
        let r = sqlx::query(
            "update stories set state = $3 where feature_id = $1 and story_id = $2 \
             and state = 'ready'",
        )
        .bind(feature_id)
        .bind(story_id)
        .bind(run_to)
        .execute(&self.pool)
        .await?;
        Ok(if r.rows_affected() == 1 {
            Outcome::Advanced
        } else {
            Outcome::Waiting
        })
    }
}

struct World {
    db: TestDb,
    design: Arc<FakeDesign>,
    stepper: Arc<FakeStepper>,
    sched: Scheduler,
    repo: i64,
}

/// A repository with one `planned` feature that has these independent stories.
async fn world(stories: &[&str]) -> World {
    let db = TestDb::migrated().await;
    let design = Arc::new(FakeDesign::default());
    let (repo,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let stepper = Arc::new(FakeStepper {
        pool: db.pool.clone(),
        ticks: Mutex::default(),
        run_to: Mutex::new("testing"),
        gate: Mutex::default(),
    });
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        for n in [3, 4] {
            let path = format!("docs/features/{n}/feature.md");
            s.files.insert(path, "# Export\n".into());
        }
    });
    let sched = Scheduler::new(db.pool.clone(), fake, design.clone(), stepper.clone(), 2.0);
    let w = World {
        db,
        design,
        stepper,
        sched,
        repo,
    };
    w.add_feature(3, stories).await;
    w
}

impl World {
    /// A `planned` feature of the repository with these independent stories.
    async fn add_feature(&self, issue: i32, stories: &[&str]) {
        store::insert_new(&self.db.pool, self.repo, issue, "Export", "body")
            .await
            .unwrap();
        let id: i64 = sqlx::query_scalar("select id from features where issue_number = $1")
            .bind(issue)
            .fetch_one(&self.db.pool)
            .await
            .unwrap();
        sqlx::query("update features set state = 'planned' where id = $1")
            .bind(id)
            .execute(&self.db.pool)
            .await
            .unwrap();
        for (i, s) in stories.iter().enumerate() {
            sqlx::query(
                "insert into stories (feature_id, story_id, position, title, after, paths, spec) \
                 values ($1, $2, $3, $2, '{}', '{src/**}', 'spec')",
            )
            .bind(id)
            .bind(*s)
            .bind(i as i32)
            .execute(&self.db.pool)
            .await
            .unwrap();
        }
    }

    async fn pause(&self) {
        pause::pause(&self.db.pool, "alice", "cli", Some("weekly window at 98 %"))
            .await
            .unwrap();
    }

    /// The state of the story, and whether it was stamped as started.
    async fn story(&self, id: &str) -> (String, bool) {
        sqlx::query_as("select state, started_at is not null from stories where story_id = $1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// No feature is in `exception` and the owner was asked nothing.
    async fn assert_no_exception(&self) {
        let states: Vec<String> = sqlx::query_scalar("select state from features")
            .fetch_all(&self.db.pool)
            .await
            .unwrap();
        assert!(states.iter().all(|s| s == "building"), "{states:?}");
        assert!(self.design.with(|d| d.items.is_empty()));
    }

    /// One pass alone: it returns while its tasks go on.
    async fn start_pass(&self) {
        tokio::time::timeout(Duration::from_secs(10), self.sched.run_repo(self.repo))
            .await
            .expect("a pass does not wait for its runs")
            .unwrap();
    }

    async fn idle(&self) {
        tokio::time::timeout(Duration::from_secs(10), self.sched.idle())
            .await
            .expect("the tasks end");
    }

    /// One pass, and the end of everything it started.
    async fn pass(&self) {
        self.start_pass().await;
        self.idle().await;
    }

    /// Wait until `story` was ticked.
    async fn ticked(&self, story: &str) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while self.stepper.ticks_of(story) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("story {story} was not ticked"));
    }
}

#[tokio::test]
async fn sys171_a_ready_story_does_not_start_while_paused_and_keeps_its_state() {
    // `a` waits for its Test run, `b` for its Build run.
    let w = world(&["a", "b"]).await;
    sqlx::query("update stories set state = 'building' where story_id = 'b'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.pause().await;

    w.pass().await;
    w.pass().await;

    assert_eq!(w.story("a").await, ("ready".to_owned(), false));
    assert_eq!(w.story("b").await.0, "building");
    let ticks = w.stepper.ticks.lock().unwrap().clone();
    assert!(ticks.is_empty(), "no run starts while paused: {ticks:?}");
    w.assert_no_exception().await;
    w.db.drop().await;
}

#[tokio::test]
async fn sys171_a_story_run_in_flight_finishes_and_is_saved_while_nothing_new_starts() {
    let w = world(&["a"]).await;
    // The Test run of `a` ends in `building`: its Build run would be next.
    *w.stepper.run_to.lock().unwrap() = "building";
    let gate = Arc::new(Semaphore::new(0));
    *w.stepper.gate.lock().unwrap() = Some(("a", gate.clone()));
    w.start_pass().await;
    w.ticked("a").await;

    w.pause().await;
    // A story that becomes ready during the pause.
    w.add_feature(4, &["x"]).await;
    w.start_pass().await;
    gate.add_permits(10);
    w.idle().await;

    assert_eq!(w.story("a").await, ("building".to_owned(), true));
    assert_eq!(w.stepper.ticks_of("a"), 1, "no Build run while paused");
    assert_eq!(w.story("x").await, ("ready".to_owned(), false));
    assert_eq!(w.stepper.ticks_of("x"), 0);
    w.assert_no_exception().await;
    w.db.drop().await;
}

#[tokio::test]
async fn sys171_after_resume_the_ready_story_starts_on_the_next_pass() {
    let w = world(&["a"]).await;
    w.pause().await;
    w.pass().await;
    assert_eq!(w.story("a").await, ("ready".to_owned(), false));
    assert_eq!(w.stepper.ticks_of("a"), 0);

    pause::resume(&w.db.pool, "alice", "cli")
        .await
        .unwrap()
        .expect("was paused");
    w.pass().await;

    assert_eq!(w.story("a").await, ("testing".to_owned(), true));
    assert_eq!(w.stepper.ticks_of("a"), 2);
    w.assert_no_exception().await;
    w.db.drop().await;
}
