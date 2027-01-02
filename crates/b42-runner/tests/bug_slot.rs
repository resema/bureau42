//! A bug slot is taken where a run is recorded (ADR-0083, SYS-221, SYS-222):
//! the real `run_step`, a fake container runtime and a TestSchema.

mod common;

use anyhow::Result;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, RunnerError, Step, StepOutcome, StepSpec, run_step};
use b42_store::{first, hold};
use common::{TestDb, fixture_lines, remote, test_db};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::path::Path;
use std::time::Duration;

/// A clone of this fails, so a refusal of the runner shows that none was tried.
const GONE: &str = "file:///nonexistent/b42-no-remote.git";

/// `test_db` has the recorded bug #1; this adds the recorded bugs #2 and #3 and
/// a feature. The runs have a pool of their own, large enough to go side by
/// side.
struct World {
    db: TestDb,
    pool: PgPool,
    bugs: [i64; 3],
    feature: i64,
    _remote: tempfile::TempDir,
    url: String,
    runs: tempfile::TempDir,
    rt: FakeRuntime,
}

async fn world() -> World {
    let db = test_db().await;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&db.schema.url)
        .await
        .unwrap();
    let mut bugs = [db.bug_id; 3];
    for issue in [2, 3] {
        bugs[issue - 1] = sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             select repo_id, $2, 't', 'recorded' from bugs where id = $1 returning id",
        )
        .bind(db.bug_id)
        .bind(issue as i32)
        .fetch_one(&pool)
        .await
        .unwrap();
    }
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         select repo_id, 4, 't', 'b', 'cut-ok' from bugs where id = $1 returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (remote, url, _) = remote();
    World {
        db,
        pool,
        bugs,
        feature,
        _remote: remote,
        url,
        runs: tempfile::tempdir().unwrap(),
        rt: FakeRuntime::with_lines(fixture_lines()),
    }
}

/// A run as the bug lane asks for it.
fn lane(step: Step, bug: i64) -> StepSpec {
    StepSpec::new(step, bug, "do it").taking_bug_slot()
}

/// A run as `b42 step run` asks for it.
fn by_hand(step: Step, bug: i64) -> StepSpec {
    StepSpec::new(step, bug, "do it by hand")
}

impl World {
    async fn run_on(&self, rt: &FakeRuntime, url: &str, mut spec: StepSpec) -> Result<StepOutcome> {
        spec.mode = RunMode::Headless;
        let req = RunRequest {
            spec,
            repo_url: url.to_owned(),
            base_branch: "main".into(),
            merge_branch: None,
            image: "b42-agent:test".into(),
            runs_dir: self.runs.path().into(),
        };
        run_step(&self.pool, rt, &FakeToken("t".into()), &ClaudeAgent, &req).await
    }

    async fn run(&self, spec: StepSpec) -> Result<StepOutcome> {
        self.run_on(&self.rt, &self.url, spec).await
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    async fn cap(&self, cap: i64) {
        sqlx::query("update repos set bug_cap = $1")
            .bind(cap)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// A run of `bug` in flight, named `hash`.
    async fn in_flight(&self, bug: i64, hash: &str, bug_slot: bool) {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, bug_slot) \
             values ($1, 'fix', $2, 'running', $3)",
        )
        .bind(bug)
        .bind(hash)
        .bind(bug_slot)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn end(&self, hash: &str) {
        sqlx::query("update step_runs set status = 'succeeded' where input_hash = $1")
            .bind(hash)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn took_slot(&self, run: i64) -> bool {
        sqlx::query_scalar("select bug_slot from step_runs where id = $1")
            .bind(run)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn run_rows(&self) -> i64 {
        sqlx::query_scalar("select count(*) from step_runs")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn assert_no_staging_left(&self) {
        let left: Vec<_> = std::fs::read_dir(self.runs.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n.to_string_lossy().starts_with(".staging-"))
            .collect();
        assert!(left.is_empty(), "left in the runs dir: {left:?}");
    }
}

/// The run was refused by the runner and said so with an error of its own.
fn assert_refused(res: Result<StepOutcome>) -> anyhow::Error {
    let err = match res {
        Ok(o) => panic!("the run {} was recorded, not refused", o.run_id),
        Err(e) => e,
    };
    assert!(
        err.downcast_ref::<RunnerError>().is_some(),
        "not a refusal of the runner: {err:#}"
    );
    err
}

/// Refused for the slot or the running bug, not by another hold on new runs.
fn assert_held_by_slot(res: Result<StepOutcome>) {
    let err = assert_refused(res);
    assert!(
        !matches!(
            err.downcast_ref::<RunnerError>(),
            Some(
                RunnerError::UsageGuard { .. }
                    | RunnerError::UsageLimit(_)
                    | RunnerError::Held { .. }
                    | RunnerError::Paused(_)
                    | RunnerError::BugFirst { .. }
                    | RunnerError::SameInput { .. }
            )
        ),
        "refused for another reason: {err:#}"
    );
}

#[tokio::test]
async fn sys221_a_third_bugs_run_is_refused_at_cap_2_and_starts_after_one_ends() {
    let w = world().await;
    let [one, two, three] = w.bugs;
    let hang = || FakeRuntime {
        hang: true,
        ..Default::default()
    };
    let (short_rt, long_rt) = (hang(), hang());
    let mut short = lane(Step::Reproduce, one);
    short.wall_timeout = Duration::from_secs(5);
    let mut long = lane(Step::Reproduce, two);
    long.wall_timeout = Duration::from_secs(120);

    let short = w.run_on(&short_rt, &w.url, short);
    let long = w.run_on(&long_rt, &w.url, long);
    let scenario = async {
        let while_both_run = async {
            tokio::time::timeout(Duration::from_secs(30), async {
                while short_rt.starts() + long_rt.starts() < 2 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("the two runs never ran at once");
            assert_held_by_slot(w.run(lane(Step::Reproduce, three)).await);
            assert_eq!((w.rt.starts(), w.run_rows().await), (0, 2));
        };
        let (ended, ()) = tokio::join!(short, while_both_run);
        let ended = ended.unwrap();
        assert!(w.took_slot(ended.run_id).await);
        // One has ended, the other goes on.
        let third = w.run(lane(Step::Reproduce, three)).await.unwrap();
        assert_eq!(third.status, "succeeded");
        assert!(w.took_slot(third.run_id).await);
    };
    tokio::select! {
        res = long => panic!("the long run ended first: {res:?}"),
        () = scenario => {}
    }
}

#[tokio::test]
async fn sys221_a_cap_of_one_gives_one_bug_step_at_a_time() {
    let w = world().await;
    let [one, two, _] = w.bugs;
    w.cap(1).await;
    // A slot taken in another repository does not count.
    let elsewhere: i64 = sqlx::query_scalar(
        "with r as (insert into repos (name, github) values ('else', 'o/else') returning id) \
         insert into bugs (repo_id, issue_number, title, state) \
         select id, 1, 't', 'recorded' from r returning id",
    )
    .fetch_one(&w.pool)
    .await
    .unwrap();
    w.in_flight(elsewhere, "elsewhere", true).await;
    let first = w.run(lane(Step::Reproduce, one)).await.unwrap();
    assert!(w.took_slot(first.run_id).await);

    w.in_flight(one, "going", true).await;
    assert_held_by_slot(w.run(lane(Step::Reproduce, two)).await);
    assert_held_by_slot(w.run(lane(Step::Fix, two)).await);
    assert_eq!((w.rt.starts(), w.run_rows().await), (1, 3));
    w.assert_no_staging_left();

    // A feature's run needs no slot and takes none.
    let shape = StepSpec::for_feature(Step::Shape, w.feature, "shape it");
    let shape = w.run(shape).await.unwrap();
    assert!(!w.took_slot(shape.run_id).await);

    w.end("going").await;
    let second = w.run(lane(Step::Reproduce, two)).await.unwrap();
    assert!(w.took_slot(second.run_id).await);
}

#[tokio::test]
async fn sys222_a_second_run_of_one_bug_is_refused_also_by_hand() {
    for bug_slot in [true, false] {
        let w = world().await;
        let [one, two, _] = w.bugs;
        w.in_flight(one, "going", bug_slot).await;

        assert_held_by_slot(w.run(lane(Step::Reproduce, one)).await);
        assert_held_by_slot(w.run(by_hand(Step::Reproduce, one)).await);
        assert_eq!((w.rt.starts(), w.run_rows().await), (0, 1));
        w.assert_no_staging_left();

        let other = w.run(lane(Step::Reproduce, two)).await.unwrap();
        assert!(w.took_slot(other.run_id).await);
        w.end("going").await;
        w.run(lane(Step::Reproduce, one)).await.unwrap();
    }
}

#[tokio::test]
async fn sys221_a_manual_run_is_not_counted() {
    let w = world().await;
    let [one, two, three] = w.bugs;
    w.cap(1).await;
    // A manual run in flight leaves the only slot free.
    w.in_flight(one, "manual", false).await;
    let lane_run = w.run(lane(Step::Reproduce, two)).await.unwrap();
    assert!(w.took_slot(lane_run.run_id).await);

    // With the slot taken a manual run still starts, and takes none.
    w.in_flight(two, "going", true).await;
    let manual = w.run(by_hand(Step::Reproduce, three)).await.unwrap();
    assert!(!w.took_slot(manual.run_id).await);
}

#[tokio::test]
async fn sys221_a_refused_run_of_the_chosen_bug_keeps_the_choice() {
    let w = world().await;
    let [one, two, _] = w.bugs;
    w.cap(1).await;
    w.in_flight(one, "going", true).await;
    first::choose(&w.pool, 2, None).await.unwrap();
    let choice = async || first::read(&w.pool).await.unwrap().map(|f| f.bug_id);

    assert_held_by_slot(w.run(lane(Step::Reproduce, two)).await);
    assert_eq!(choice().await, Some(two));
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 1));
    w.assert_no_staging_left();

    w.end("going").await;
    w.run(lane(Step::Reproduce, two)).await.unwrap();
    assert_eq!(choice().await, None);
}

#[tokio::test]
async fn sys221_the_slot_and_the_running_bug_are_judged_before_anything_is_cloned() {
    let w = world().await;
    let [one, two, _] = w.bugs;
    w.cap(1).await;
    w.in_flight(one, "going", true).await;
    assert_held_by_slot(w.run_on(&w.rt, GONE, lane(Step::Reproduce, two)).await);
    assert_held_by_slot(w.run_on(&w.rt, GONE, lane(Step::Reproduce, one)).await);
    assert_held_by_slot(w.run_on(&w.rt, GONE, by_hand(Step::Reproduce, one)).await);
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 1));
}

#[tokio::test]
async fn sys221_the_plan_windows_refusal_comes_before_the_slots() {
    let w = world().await;
    let [one, two, _] = w.bugs;
    w.cap(1).await;
    w.in_flight(one, "going", true).await;
    w.exec("delete from plan_usage_readings").await;
    b42_testdb::seed_usage_reading(&w.pool, 90.0).await;
    for bug in [one, two] {
        let err = assert_refused(w.run(lane(Step::Reproduce, bug)).await);
        assert!(
            matches!(
                err.downcast_ref::<RunnerError>(),
                Some(RunnerError::UsageGuard { .. })
            ),
            "{err:#}"
        );
    }
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 1));
}

/// How many sessions of this test's schema wait for the plan window's lock.
async fn lock_waiters(pool: &PgPool, schema: &str) -> i64 {
    sqlx::query_scalar(
        "select count(*) from pg_locks l join pg_stat_activity a on a.pid = l.pid \
         where a.application_name = $1 and l.locktype = 'advisory' and not l.granted \
           and ((l.classid::bigint << 32) | l.objid::bigint) \
               = hashtextextended(current_schema() || ':plan-window', 0)",
    )
    .bind(schema)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// How many runs have cloned into their staging folders.
fn clones(runs: &Path) -> usize {
    std::fs::read_dir(runs).map_or(0, |d| {
        d.flatten()
            .filter(|e| {
                e.file_name().to_string_lossy().starts_with(".staging-")
                    && e.path().join("work/f.txt").exists()
            })
            .count()
    })
}

/// Start both runs so that each passes its early judgment before either can be
/// recorded: only the judgment at the reservation can then refuse one.
async fn reserve_at_once(w: &World, a: StepSpec, b: StepSpec) {
    let schema = w.db.schema.name.as_str();
    // No run can be recorded while this is held; reading the runs still works.
    let mut rows = w.pool.begin().await.unwrap();
    sqlx::query("lock table step_runs in exclusive mode")
        .execute(&mut *rows)
        .await
        .unwrap();
    // Both queue for the plan window's lock, then get it one after the other.
    let mut window = w.pool.begin().await.unwrap();
    hold::lock(&mut window).await.unwrap();
    let release = async {
        tokio::time::timeout(Duration::from_secs(30), async {
            while lock_waiters(&w.pool, schema).await < 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            window.commit().await.unwrap();
            while clones(w.runs.path()) < 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the two runs never both passed the early judgment");
        rows.commit().await.unwrap();
    };
    let (a, b, ()) = tokio::join!(w.run(a), w.run(b), release);
    let (won, lost): (Vec<_>, Vec<_>) = [a, b].into_iter().partition(Result::is_ok);
    assert_eq!((won.len(), lost.len()), (1, 1), "{won:?} {lost:?}");
    for res in lost {
        assert_held_by_slot(res);
    }
    assert_eq!((w.rt.starts(), w.run_rows().await), (1, 1));
    w.assert_no_staging_left();
}

#[tokio::test]
async fn sys221_of_two_reservations_for_the_last_slot_only_one_is_recorded() {
    let w = world().await;
    let [one, two, _] = w.bugs;
    w.cap(1).await;
    reserve_at_once(&w, lane(Step::Reproduce, one), lane(Step::Reproduce, two)).await;
}

#[tokio::test]
async fn sys222_of_two_reservations_for_one_bug_only_one_is_recorded() {
    let w = world().await;
    let [one, _, _] = w.bugs;
    reserve_at_once(
        &w,
        lane(Step::Reproduce, one),
        by_hand(Step::Reproduce, one),
    )
    .await;
}
