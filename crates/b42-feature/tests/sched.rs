//! The story scheduler (G3 B1): DAG order, the cap, the usage guard, exceptions, `built`.
//! A fake stepper plays B2's story lane: a tick moves a `ready` story to `testing`.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, ci_green};
use b42_bug::ports::{CiStatus, PlanWindowHeld};
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{AcceptStepper, Scheduler, StoryStepper};
use b42_feature::store;
use common::TestDb;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

struct FakeStepper {
    pool: PgPool,
    ticks: Mutex<Vec<String>>,
    /// Plays the runner's guard: every tick fails with `PlanWindowHeld`.
    refuse: bool,
    /// When set, a tick of a `ready` story is a run: it takes a while and ends in this state.
    run_to: Mutex<Option<&'static str>>,
    /// Runs going on now, and the most there were at once.
    runs: Mutex<(usize, usize)>,
    /// The plan usage read once a run has ended, in percent.
    read_after_run: Mutex<Option<f64>>,
    /// A tick of these stories waits until the test lets it go on.
    gates: Mutex<HashMap<String, Arc<Semaphore>>>,
    /// The first tick of these stories panics.
    panics: Mutex<HashSet<String>>,
    /// Every tick of these stories fails, as a run that fails or times out.
    fails: Mutex<HashSet<String>>,
}

impl FakeStepper {
    fn gate(&self, story: &str) -> Arc<Semaphore> {
        let gate = Arc::new(Semaphore::new(0));
        self.gates
            .lock()
            .unwrap()
            .insert(story.to_owned(), gate.clone());
        gate
    }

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
        if self.panics.lock().unwrap().remove(story_id) {
            panic!("story {story_id} panics");
        }
        let gate = self.gates.lock().unwrap().get(story_id).cloned();
        if let Some(gate) = gate {
            gate.acquire().await?.forget();
        }
        if self.fails.lock().unwrap().contains(story_id) {
            anyhow::bail!("the run of story {story_id} failed");
        }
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
                let read = *self.read_after_run.lock().unwrap();
                if let Some(pct) = read {
                    b42_testdb::seed_usage_reading(&self.pool, pct).await;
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
    fake.with(|s| {
        s.files
            .insert("docs/features/3/feature.md".into(), "# Export\n".into());
    });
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
        read_after_run: Mutex::default(),
        gates: Mutex::default(),
        panics: Mutex::default(),
        fails: Mutex::default(),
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

    /// One pass, and the end of everything it started.
    async fn pass(&self) {
        self.start_pass().await;
        self.sched.idle().await;
    }

    /// One pass alone: it returns while its tasks go on.
    async fn start_pass(&self) {
        tokio::time::timeout(Duration::from_secs(10), self.sched.run_repo(self.repo))
            .await
            .expect("a pass does not wait for its runs")
            .unwrap();
    }

    /// Wait until `story` was ticked `n` times.
    async fn ticked(&self, story: &str, n: usize) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while self.stepper.ticks_of(story) < n {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("story {story} was not ticked {n} times"));
    }

    /// A second `planned` feature of the repository with these stories.
    async fn add_feature(&self, stories: &[&str]) {
        self.fake.with(|s| {
            s.files
                .insert("docs/features/4/feature.md".into(), "# Import\n".into());
        });
        store::insert_new(&self.db.pool, self.repo, 4, "Import", "body")
            .await
            .unwrap();
        let id: i64 = sqlx::query_scalar("select id from features where issue_number = 4")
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

/// #204: the story lane's log says why a story waits. The log is the process's stderr, so the
/// test runs itself again as a child and reads the child's.
#[tokio::test]
async fn issue204_the_story_lane_logs_why_a_story_waits() {
    const NAME: &str = "issue204_the_story_lane_logs_why_a_story_waits";
    const CHILD: &str = "B42_TEST_ISSUE204_CHILD";
    if std::env::var_os(CHILD).is_some() {
        // The stepper refuses with `PlanWindowHeld("window held")`.
        let w = world(&[("a", &[])], true).await;
        w.pass().await;
        assert_eq!(w.stepper.ticks_of("a"), 1);
        w.db.drop().await;
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([NAME, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{log}");
    let line = log
        .lines()
        .find(|l| l.starts_with("b42d: story ") && l.contains("/a: "))
        .unwrap_or_else(|| panic!("no line about story a: {log}"));
    assert!(line.contains("window held"), "the reason is lost: {line}");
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
    // Each run ends `green`, which frees its place for the next pass: two passes, two at once.
    *w.stepper.run_to.lock().unwrap() = Some("green");
    w.pass().await;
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
    *w.stepper.read_after_run.lock().unwrap() = Some(88.0);
    w.pass().await;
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
    b42_testdb::seed_usage_reading(&w.db.pool, 88.0).await;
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
    sqlx::query(
        "insert into step_runs (feature_id, story_id, step, input_hash, status) \
         select feature_id, story_id, 'test', story_id, 'succeeded' from stories \
         where story_id = 'a'",
    )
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
    sqlx::query(
        "insert into step_runs (feature_id, story_id, step, input_hash, status) \
         select feature_id, story_id, 'test', story_id, 'succeeded' from stories",
    )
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

#[tokio::test]
async fn bug155_a_dropped_story_asks_once_and_go_on_without_builds_the_feature() {
    let w = world(
        &[("alpha", &[]), ("beta", &["alpha"]), ("gamma", &[])],
        false,
    )
    .await;
    w.fake.with(|s| s.main_ci = ci_green());
    w.pass().await;
    w.set("alpha", "dropped").await;
    w.pass().await;
    assert!(
        w.design.with(|d| d.items.is_empty()),
        "gamma can still move on"
    );

    w.set("gamma", "shipped").await;
    w.pass().await;
    w.pass().await;
    let items = w.design.with(|d| d.items.clone());
    assert_eq!(items.len(), 1, "one item for the feature: {items:?}");
    let (_, _, title, body, options) = &items[0];
    let text = format!("{title}\n{body}");
    assert!(text.contains("alpha") && text.contains("beta"), "{text}");
    assert_eq!(options, &["go on without", "drop"]);

    w.design.answer(1, "go on without", None);
    w.pass().await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "beta"), "dropped");
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_a_long_run_does_not_hold_up_the_next_pass() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    *w.stepper.run_to.lock().unwrap() = Some("green");
    let a = w.stepper.gate("a");
    w.set("b", "exception").await;
    w.start_pass().await;
    w.ticked("a", 1).await;
    // While a's run goes on: a new feature is planned, and b's exception is asked again.
    w.add_feature(&["x"]).await;
    w.start_pass().await;
    w.ticked("x", 1).await;
    assert_eq!(w.stepper.ticks_of("b"), 2);
    assert_eq!(w.stepper.ticks_of("a"), 1, "a is not driven twice");
    a.add_permits(10);
    w.sched.idle().await;
    let s = w.states().await;
    assert_eq!(
        (st(&s, "a").as_str(), st(&s, "x").as_str()),
        ("green", "green")
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_the_cap_holds_across_passes_and_features() {
    let w = world(&[("a", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 2\n".into()));
    *w.stepper.run_to.lock().unwrap() = Some("green");
    let (a, x) = (w.stepper.gate("a"), w.stepper.gate("x"));
    w.start_pass().await;
    w.ticked("a", 1).await;
    w.add_feature(&["x", "y"]).await;
    w.start_pass().await;
    w.ticked("x", 1).await;
    w.start_pass().await;
    let s = w.states().await;
    assert_eq!(st(&s, "y"), "ready", "two runs go on: no third");
    assert_eq!(w.stepper.ticks_of("y"), 0);
    a.add_permits(10);
    x.add_permits(10);
    w.sched.idle().await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "y"), "green");
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_a_task_that_panics_gives_its_story_back() {
    let w = world(&[("a", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 1\n".into()));
    w.stepper.panics.lock().unwrap().insert("a".into());
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "ready");
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "testing");
    w.db.drop().await;
}

/// #258: a `building` story whose runs keep failing has no run going on between two of them.
/// Its feature comes after the other one, so a pass asks for c's slot while a has no run.
#[tokio::test]
async fn issue258_a_story_that_keeps_failing_holds_no_slot_between_its_runs() {
    let w = world(&[("b", &[]), ("c", &[])], false).await;
    w.fake.with(|s| s.config = Some("story_cap = 2\n".into()));
    w.add_feature(&["a"]).await;
    w.set("a", "building").await;
    w.stepper.fails.lock().unwrap().insert("a".into());
    // c is not to be started yet.
    w.set("c", "dropped").await;
    // b's run goes on throughout: it has one of the two slots.
    let b = w.stepper.gate("b");
    // a fails in a loop.
    for n in 1..=3 {
        w.start_pass().await;
        w.ticked("a", n).await;
        // Time for the failed run's task to end.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    w.ticked("b", 1).await;
    w.set("c", "ready").await;
    w.start_pass().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let s = w.states().await;
    assert_eq!(st(&s, "a"), "building");
    assert_eq!(st(&s, "c"), "testing", "the second slot is free for c");
    b.add_permits(10);
    w.sched.idle().await;
    w.db.drop().await;
}

#[tokio::test]
async fn sys37_one_scheduler_per_repository() {
    let w = world(&[("a", &[])], false).await;
    w.pass().await;
    let other_stepper = w.stepper.clone();
    let other = Scheduler::new(
        w.db.pool.clone(),
        w.fake.clone(),
        w.design.clone(),
        other_stepper,
        2.0,
    );
    other.run_repo(w.repo).await.unwrap();
    other.idle().await;
    assert_eq!(w.stepper.ticks_of("a"), 2, "the first pass's ticks only");
    w.db.drop().await;
}

#[tokio::test]
async fn f188_no_story_takes_a_slot_while_the_chosen_bug_holds() {
    let w = world(&[("a", &[]), ("b", &[])], false).await;
    // `b` waits for a Build run, `a` for its Test run.
    sqlx::query("update stories set state = 'building' where story_id = 'b'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    // The chosen bug is in another repository: it holds there too.
    sqlx::query(
        "with r as (insert into repos (name, github) values ('other', 'o/other') returning id) \
         insert into bugs (repo_id, issue_number, title, state) \
         select id, 9, 't', 'recorded' from r",
    )
    .execute(&w.db.pool)
    .await
    .unwrap();
    b42_store::first::choose(&w.db.pool, 9, None).await.unwrap();
    w.pass().await;
    assert!(w.stepper.ticks.lock().unwrap().is_empty());
    let s = w.states().await;
    assert_eq!(
        (st(&s, "a").as_str(), st(&s, "b").as_str()),
        ("ready", "building")
    );
    let started: i64 =
        sqlx::query_scalar("select count(*) from stories where started_at is not null")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(started, 0);
    assert!(w.design.with(|d| d.items.is_empty()));

    b42_store::first::delete(&w.db.pool).await.unwrap();
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "testing");
    assert_eq!(w.stepper.ticks_of("b"), 1);
    w.db.drop().await;
}

struct SlowAccept {
    ticks: Mutex<usize>,
    gate: Semaphore,
}

#[async_trait]
impl AcceptStepper for SlowAccept {
    async fn tick(&self, _feature_id: i64) -> Result<Outcome> {
        *self.ticks.lock().unwrap() += 1;
        self.gate.acquire().await?.forget();
        Ok(Outcome::Waiting)
    }
}

#[tokio::test]
async fn sys47_one_accept_run_per_feature_across_passes() {
    let w = world(&[("a", &[])], false).await;
    sqlx::query("update features set state = 'built'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    let accept = Arc::new(SlowAccept {
        ticks: Mutex::default(),
        gate: Semaphore::new(0),
    });
    let sched = Scheduler::new(
        w.db.pool.clone(),
        w.fake.clone(),
        w.design.clone(),
        w.stepper.clone(),
        2.0,
    )
    .with_acceptor(accept.clone());
    for _ in 0..3 {
        sched.run_repo(w.repo).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(*accept.ticks.lock().unwrap(), 1);
    accept.gate.add_permits(1);
    sched.idle().await;
    w.db.drop().await;
}

// #190, story story-gate: the scheduler asks a gate per story step (SYS-122).

use b42_bug::ports::Step;
use b42_feature::ports::StepGate;

/// A gate that holds the steps it was told to, each with its reason.
struct FakeGate {
    holds: Mutex<Vec<(Step, &'static str)>>,
}

impl FakeGate {
    fn holding(holds: &[(Step, &'static str)]) -> Arc<FakeGate> {
        Arc::new(FakeGate {
            holds: Mutex::new(holds.to_vec()),
        })
    }

    fn set(&self, holds: &[(Step, &'static str)]) {
        *self.holds.lock().unwrap() = holds.to_vec();
    }
}

#[async_trait]
impl StepGate for FakeGate {
    async fn waits(&self, step: Step) -> Result<Option<String>> {
        Ok(self
            .holds
            .lock()
            .unwrap()
            .iter()
            .find(|(s, _)| *s == step)
            .map(|(_, why)| (*why).to_owned()))
    }
}

impl World {
    fn gated(self, gate: Arc<FakeGate>) -> World {
        World {
            sched: self.sched.with_gate(gate),
            ..self
        }
    }

    async fn sql(&self, sql: &str) {
        sqlx::query(sql).execute(&self.db.pool).await.unwrap();
    }

    fn cap(&self, cap: usize) {
        self.fake
            .with(|s| s.config = Some(format!("story_cap = {cap}\n")));
    }
}

const FULL: &str = "Claude's window is full";

#[tokio::test]
async fn gate_three_stories_waiting_to_build_do_not_stop_a_fourth_stories_test() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &[])], false)
        .await
        .gated(FakeGate::holding(&[(Step::Build, FULL)]));
    w.sql("update stories set state = 'building' where story_id <> 'd'")
        .await;
    // Claude's window is full; the gate lets a Test, routed to Codex, start all the same.
    b42_testdb::seed_usage_reading(&w.db.pool, 99.0).await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "d"), "testing");
    for story in ["a", "b", "c"] {
        assert_eq!(w.stepper.ticks_of(story), 0, "{story} waits to Build");
        assert_eq!(st(&w.states().await, story), "building");
    }
    w.db.drop().await;
}

#[tokio::test]
async fn gate_stories_waiting_for_ci_on_their_build_head_still_fill_the_cap() {
    let w = world(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &[])], false)
        .await
        .gated(FakeGate::holding(&[(Step::Build, FULL)]));
    w.sql("update stories set state = 'building', green_sha = 'abc' where story_id <> 'd'")
        .await;
    b42_testdb::seed_usage_reading(&w.db.pool, 99.0).await;
    w.pass().await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "d"), "ready");
    assert_eq!(w.stepper.ticks_of("d"), 0);
    // One of them moves on: its place is free.
    w.set("a", "green").await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "d"), "testing");
    w.db.drop().await;
}

#[tokio::test]
async fn gate_runs_never_exceed_the_cap_while_other_stories_wait() {
    let stories: [(&str, &[&str]); 8] = [
        ("a", &[]),
        ("b", &[]),
        ("c", &[]),
        ("d", &[]),
        ("e", &[]),
        ("f", &[]),
        ("g", &[]),
        ("h", &[]),
    ];
    let w = world(&stories, false)
        .await
        .gated(FakeGate::holding(&[(Step::Build, FULL)]));
    w.sql("update stories set state = 'building' where story_id in ('a', 'b', 'c')")
        .await;
    b42_testdb::seed_usage_reading(&w.db.pool, 99.0).await;
    *w.stepper.run_to.lock().unwrap() = Some("green");
    w.pass().await;
    assert_eq!(w.stepper.runs.lock().unwrap().1, 3);
    w.pass().await;
    assert_eq!(w.stepper.runs.lock().unwrap().1, 3);
    let s = w.states().await;
    for story in ["d", "e", "f", "g", "h"] {
        assert_eq!(st(&s, story), "green", "{story}: {s:?}");
    }
    w.db.drop().await;
}

#[tokio::test]
async fn gate_a_held_test_takes_no_slot() {
    let gate = FakeGate::holding(&[(Step::Test, FULL)]);
    let w = world(&[("a", &[]), ("b", &[])], false)
        .await
        .gated(gate.clone());
    w.cap(1);
    w.sql("update stories set state = 'building' where story_id = 'b'")
        .await;
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "ready");
    assert_eq!(w.stepper.ticks_of("a"), 0);
    assert_eq!(w.stepper.ticks_of("b"), 1, "b's Build has the one slot");
    let started: bool =
        sqlx::query_scalar("select started_at is not null from stories where story_id = 'a'")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert!(!started, "a held story is not started");
    // A later pass asks the gate again.
    w.set("b", "shipped").await;
    gate.set(&[]);
    w.pass().await;
    assert_eq!(st(&w.states().await, "a"), "testing");
    w.db.drop().await;
}

#[tokio::test]
async fn gate_a_held_resolve_takes_no_slot_and_runs_once_the_gate_lets_it() {
    let gate = FakeGate::holding(&[(Step::Resolve, FULL)]);
    let w = world(&[("a", &[]), ("b", &[])], false)
        .await
        .gated(gate.clone());
    w.cap(1);
    w.sql("update stories set state = 'queued', input = 'conflict' where story_id = 'a'")
        .await;
    w.pass().await;
    assert_eq!(w.stepper.ticks_of("a"), 0, "a's Resolve waits");
    assert_eq!(st(&w.states().await, "b"), "testing");
    w.set("b", "green").await;
    gate.set(&[]);
    w.pass().await;
    assert!(w.stepper.ticks_of("a") >= 1);
    w.db.drop().await;
}

#[tokio::test]
async fn gate_the_reason_is_logged_once_per_pass_and_reason() {
    const NAME: &str = "gate_the_reason_is_logged_once_per_pass_and_reason";
    const CHILD: &str = "B42_TEST_STORY_GATE_LOG_CHILD";
    const BUILD: &str = "no room for any Build";
    const RESOLVE: &str = "no budget for any Resolve";
    if std::env::var_os(CHILD).is_some() {
        let w = world(&[("a", &[]), ("b", &[]), ("c", &[]), ("r", &[])], false)
            .await
            .gated(FakeGate::holding(&[
                (Step::Build, BUILD),
                (Step::Resolve, RESOLVE),
            ]));
        w.sql("update stories set state = 'building' where story_id <> 'r'")
            .await;
        w.sql("update stories set state = 'queued', input = 'conflict' where story_id = 'r'")
            .await;
        w.pass().await;
        w.pass().await;
        assert!(w.stepper.ticks.lock().unwrap().is_empty());
        w.db.drop().await;
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([NAME, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{log}");
    for reason in [BUILD, RESOLVE] {
        let lines = log.lines().filter(|l| l.contains(reason)).count();
        assert_eq!(lines, 2, "two passes, one line each for {reason:?}: {log}");
    }
}

#[tokio::test]
async fn gate_f188_a_bug_put_first_holds_stories_only_while_the_gate_lets_its_step_start() {
    for (state, own, other) in [
        ("recorded", Step::Reproduce, Step::Fix),
        ("red", Step::Fix, Step::Reproduce),
    ] {
        let gate = FakeGate::holding(&[(own, FULL)]);
        let w = world(&[("a", &[]), ("b", &["a"])], false)
            .await
            .gated(gate.clone());
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, state) values ($1, 9, 't', $2)",
        )
        .bind(w.repo)
        .bind(state)
        .execute(&w.db.pool)
        .await
        .unwrap();
        b42_store::first::choose(&w.db.pool, 9, None).await.unwrap();

        // The bug's own step waits: it holds no story.
        w.pass().await;
        assert_eq!(st(&w.states().await, "a"), "testing", "{state}");

        // The gate would let it start: it holds the stories again, whatever other step waits.
        gate.set(&[(other, FULL)]);
        w.set("a", "shipped").await;
        w.pass().await;
        assert_eq!(st(&w.states().await, "b"), "ready", "{state}");
        assert_eq!(w.stepper.ticks_of("b"), 0, "{state}");
        w.db.drop().await;
    }
}
