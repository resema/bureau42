//! The story scheduler (G3 B1): DAG order, the cap, the usage guard, exceptions, `built`.
//! A fake stepper plays B2's story lane: a tick moves a `ready` story to `testing`.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, ci_green};
use b42_bug::ports::{CiStatus, PlanWindowHeld};
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use common::TestDb;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct FakeStepper {
    pool: PgPool,
    ticks: Mutex<Vec<String>>,
    /// Plays the runner's guard: every tick fails with `PlanWindowHeld`.
    refuse: bool,
    /// When set, a tick of a `ready` story is a run: it takes a while and ends in this state.
    run_to: Mutex<Option<&'static str>>,
    /// Runs going on now, and the most there were at once.
    runs: Mutex<(usize, usize)>,
    /// Plan usage a run reports when it ends.
    run_usage: Mutex<Option<f64>>,
}

#[async_trait]
impl StoryStepper for FakeStepper {
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        self.ticks.lock().unwrap().push(story_id.to_owned());
        if self.refuse {
            return Err(PlanWindowHeld("window held".into()).into());
        }
        let run_to = *self.run_to.lock().unwrap();
        if run_to.is_some() {
            // A `queued` story with no entry and an input is Resolve's.
            let (ready, resolve): (bool, bool) = sqlx::query_as(
                "select state = 'ready', coalesce(state = 'queued' and queue_entry_id is null \
                 and input is not null, false) from stories \
                 where feature_id = $1 and story_id = $2",
            )
            .bind(feature_id)
            .bind(story_id)
            .fetch_one(&self.pool)
            .await?;
            if ready || resolve {
                {
                    let mut runs = self.runs.lock().unwrap();
                    runs.0 += 1;
                    runs.1 = runs.1.max(runs.0);
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
                self.runs.lock().unwrap().0 -= 1;
                let usage = *self.run_usage.lock().unwrap();
                if let Some(pu) = usage {
                    sqlx::query(
                        "insert into step_runs (feature_id, step, input_hash, status, plan_usage) \
                         values ($1, 'test', $2, 'succeeded', $3)",
                    )
                    .bind(feature_id)
                    .bind(story_id)
                    .bind(pu)
                    .execute(&self.pool)
                    .await?;
                }
            }
            if resolve {
                sqlx::query(
                    "update stories set input = null where feature_id = $1 and story_id = $2",
                )
                .bind(feature_id)
                .bind(story_id)
                .execute(&self.pool)
                .await?;
                return Ok(Outcome::Waiting);
            }
        }
        let r = sqlx::query(
            "update stories set state = $3 where feature_id = $1 and story_id = $2 \
             and state = 'ready'",
        )
        .bind(feature_id)
        .bind(story_id)
        .bind(run_to.unwrap_or("testing"))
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
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    stepper: Arc<FakeStepper>,
    sched: Scheduler,
    repo: i64,
    feature: i64,
}

/// A `planned` feature with `stories` (id, after) in order.
async fn world(stories: &[(&str, &[&str])], refuse: bool) -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let (repo,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo, 3, "Export", "body")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
    for (i, (id, after)) in stories.iter().enumerate() {
        let after: Vec<String> = after.iter().map(|a| (*a).to_owned()).collect();
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec) \
             values ($1, $2, $3, $2, $4, '{src/**}', 'spec')",
        )
        .bind(feature)
        .bind(*id)
        .bind(i as i32)
        .bind(after)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let stepper = Arc::new(FakeStepper {
        pool: db.pool.clone(),
        ticks: Mutex::default(),
        refuse,
        run_to: Mutex::default(),
        runs: Mutex::default(),
        run_usage: Mutex::default(),
    });
    let sched = Scheduler::new(
        db.pool.clone(),
        fake.clone(),
        design.clone(),
        stepper.clone(),
        2.0,
    );
    World {
        db,
        fake,
        design,
        stepper,
        sched,
        repo,
        feature,
    }
}

impl World {
    async fn states(&self) -> Vec<(String, String)> {
        sqlx::query_as("select story_id, state from stories order by position")
            .fetch_all(&self.db.pool)
            .await
            .unwrap()
    }

    async fn set(&self, story: &str, state: &str) {
        sqlx::query(
            "update stories set state = $2, pr_number = 7, shipped_at = now() \
             where story_id = $1",
        )
        .bind(story)
        .bind(state)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    async fn pass(&self) {
        self.sched.run_repo(self.repo).await.unwrap();
    }
}

fn st(v: &[(String, String)], id: &str) -> String {
    v.iter().find(|(i, _)| i == id).unwrap().1.clone()
}

#[tokio::test]
async fn sys37_dag_a_and_b_start_together_and_c_waits_for_both() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &["a", "b"])], false).await;
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");
    let s = w.states().await;
    assert_eq!(
        (
            st(&s, "a").as_str(),
            st(&s, "b").as_str(),
            st(&s, "c").as_str()
        ),
        ("testing", "testing", "waiting")
    );
    // One parent shipped is not enough.
    w.set("a", "shipped").await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "c"), "waiting");
    w.set("b", "shipped").await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "c"), "testing");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_cap_of_three_with_four_ready_stories() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &[])], false).await;
    w.pass().await;
    let s = w.states().await;
    assert_eq!(s.iter().filter(|(_, x)| x == "testing").count(), 3);
    assert_eq!(st(&s, "d"), "ready");
    // A story that is `green` no longer counts: d starts.
    w.set("a", "green").await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "d"), "testing");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_cap_comes_from_bureau42_toml() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    w.pass().await;
    let s = w.states().await;
    assert_eq!(s.iter().filter(|(_, x)| x == "testing").count(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_independent_stories_run_at_the_same_time() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &["a", "b"])], false).await;
    *w.stepper.run_to.lock().unwrap() = Some("testing");
    w.pass().await;
    assert_eq!(w.stepper.runs.lock().unwrap().1, 2);
    assert_eq!(st(&w.states().await, "c"), "waiting");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_the_cap_holds_while_runs_are_going_on() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 2\n".into()));
    // Each run ends `green`, which frees its place: all four run in one pass, two at once.
    *w.stepper.run_to.lock().unwrap() = Some("green");
    w.pass().await;
    assert_eq!(w.stepper.runs.lock().unwrap().1, 2);
    let s = w.states().await;
    assert!(s.iter().all(|(_, x)| x == "green"), "{s:?}");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_a_resolve_run_counts_against_the_cap() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    *w.stepper.run_to.lock().unwrap() = Some("green");
    sqlx::query("update stories set state = 'queued', input = 'conflict' where story_id <> 'c'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.pass().await;
    // Two Resolves and one Test want to run; one at a time.
    assert_eq!(w.stepper.runs.lock().unwrap().1, 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_a_resolve_waits_while_the_cap_is_taken_by_a_building_story() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    *w.stepper.run_to.lock().unwrap() = Some("green");
    sqlx::query(
        "update stories set state = case story_id when 'a' then 'testing' else 'queued' end, \
         input = 'conflict'",
    )
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.pass().await;
    assert_eq!(*w.stepper.ticks.lock().unwrap(), ["a"]);
    w.db.drop().await;
}

#[tokio::test]
async fn sys38_a_window_that_closes_during_a_pass_starts_no_further_run() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    *w.stepper.run_to.lock().unwrap() = Some("green");
    *w.stepper.run_usage.lock().unwrap() = Some(1.9);
    w.pass().await;
    let s = w.states().await;
    assert_eq!(
        (st(&s, "a").as_str(), st(&s, "b").as_str()),
        ("green", "ready")
    );
    assert!(!w.stepper.ticks.lock().unwrap().contains(&"b".to_owned()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys38_held_window_starts_nothing_and_is_no_failure() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    sqlx::query(
        "insert into step_runs (feature_id, step, input_hash, status, plan_usage) \
         values ($1, 'shape', 'h', 'succeeded', 1.9)",
    )
    .bind(w.feature)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.pass().await;
    let s = w.states().await;
    // Ready is set (no run), nothing is started.
    assert_eq!(
        (st(&s, "a").as_str(), st(&s, "b").as_str()),
        ("ready", "ready")
    );
    assert!(w.stepper.ticks.lock().unwrap().is_empty());
    assert_eq!(w.feature_state().await, "building");
    assert!(w.design.with(|d| d.items.is_empty()));
    w.db.drop().await;
}

#[tokio::test]
async fn sys38_a_refusal_by_the_runner_guard_changes_nothing() {
    let w = world(&[("a", &[])], true).await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "ready");
    assert_eq!(w.stepper.ticks.lock().unwrap().len(), 1);
    assert!(w.design.with(|d| d.items.is_empty()));
    assert_eq!(w.feature_state().await, "building");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_an_exception_blocks_only_its_dependants() {
    let w = world(
        &[("a", &[]), ("b", &[]), ("c", &["a"]), ("d", &["b"])],
        false,
    )
    .await;
    w.pass().await;
    w.set("a", "exception").await;
    w.set("b", "shipped").await;
    w.pass().await;
    let s = w.states().await;
    assert_eq!(st(&s, "c"), "waiting");
    assert_eq!(st(&s, "d"), "testing");
    assert_eq!(w.feature_state().await, "building");
    w.db.drop().await;
}

#[tokio::test]
async fn sys41_built_only_when_all_shipped_and_main_is_green() {
    let w = world(&[("a", &[]), ("b", &["a"])], false).await;
    w.pass().await;
    w.set("a", "shipped").await;
    w.pass().await;
    w.set("b", "queued").await;
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");

    w.set("b", "shipped").await;
    w.fake.with(|s| s.main_ci = CiStatus::Pending);
    w.pass().await;
    assert_eq!(w.feature_state().await, "building", "main CI pending");

    w.fake.with(|s| s.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    let stamped: bool = sqlx::query_scalar("select built_at is not null from features")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert!(stamped, "entering built sets built_at");
    w.db.drop().await;
}

#[tokio::test]
async fn sys41_red_main_raises_an_exception() {
    let w = world(&[("a", &[])], false).await;
    w.pass().await;
    w.set("a", "shipped").await;
    w.fake.with(|s| {
        s.main_ci = CiStatus::Failure {
            url: "u".into(),
            failed: vec![],
            log: String::new(),
        }
    });
    w.pass().await;
    assert_eq!(w.feature_state().await, "exception");
    assert_eq!(w.design.with(|d| d.items.len()), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_a_cycle_or_unknown_after_raises_an_exception() {
    for plan in [
        vec![("a", vec!["b"]), ("b", vec!["a"])],
        vec![("a", vec!["nope"])],
    ] {
        let stories: Vec<(&str, Vec<&str>)> = plan;
        let refs: Vec<(&str, &[&str])> = stories.iter().map(|(i, a)| (*i, a.as_slice())).collect();
        let w = world(&refs, false).await;
        w.pass().await;
        assert_eq!(w.feature_state().await, "exception");
        assert_eq!(w.design.with(|d| d.items.len()), 1);
        assert!(w.stepper.ticks.lock().unwrap().is_empty());
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys36_green_queued_and_exception_stories_are_ticked_every_pass() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[])], true).await;
    w.set("a", "green").await;
    w.set("b", "queued").await;
    w.set("c", "exception").await;
    w.pass().await;
    let mut ticked = w.stepper.ticks.lock().unwrap().clone();
    ticked.sort();
    assert_eq!(ticked, ["a", "b", "c"]);
    w.db.drop().await;
}

#[tokio::test]
async fn satisfied_a_story_after_a_satisfied_story_starts_and_shipped_plus_satisfied_is_built() {
    let w = world(&[("a", &[]), ("b", &["a"])], false).await;
    w.pass().await;
    sqlx::query("update stories set state = 'satisfied' where story_id = 'a'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.pass().await;
    assert_eq!(
        st(&w.states().await, "b"),
        "testing",
        "after a satisfied story"
    );

    w.set("b", "shipped").await;
    w.fake.with(|s| s.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

#[tokio::test]
async fn satisfied_all_stories_satisfied_is_built_when_main_head_is_green() {
    let w = world(&[("a", &[]), ("b", &["a"])], false).await;
    w.pass().await;
    sqlx::query("update stories set state = 'satisfied'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.fake.with(|s| s.main_ci = CiStatus::Pending);
    w.pass().await;
    assert_eq!(w.feature_state().await, "building", "main CI pending");
    w.fake.with(|s| s.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

#[tokio::test]
async fn satisfied_a_dropped_story_still_blocks_built() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    w.pass().await;
    w.set("a", "shipped").await;
    w.set("b", "dropped").await;
    w.fake.with(|s| s.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");
    w.db.drop().await;
}
