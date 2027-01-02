//! A bug put first holds every other run at its reservation (F188, ADR-0043,
//! arc42 08 "Tests of a bug put first"): the real `run_step`, a fake container
//! runtime and a TestSchema.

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

/// `test_db` has the recorded bug #1; this adds the recorded bug #2 and a
/// feature, and keeps a remote and a runs dir.
struct World {
    db: TestDb,
    other: i64,
    chosen: i64,
    feature: i64,
    _remote: tempfile::TempDir,
    url: String,
    runs: tempfile::TempDir,
    rt: FakeRuntime,
}

async fn world() -> World {
    let db = test_db().await;
    let chosen: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         select repo_id, 2, 't', 'recorded' from bugs where id = $1 returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         select repo_id, 3, 't', 'b', 'cut-ok' from bugs where id = $1 returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (remote, url, _) = remote();
    World {
        other: db.bug_id,
        chosen,
        feature,
        db,
        _remote: remote,
        url,
        runs: tempfile::tempdir().unwrap(),
        rt: FakeRuntime::with_lines(fixture_lines()),
    }
}

impl World {
    async fn run_from(&self, url: &str, mut spec: StepSpec) -> Result<StepOutcome> {
        spec.mode = RunMode::Headless;
        let req = RunRequest {
            spec,
            repo_url: url.to_owned(),
            base_branch: "main".into(),
            merge_branch: None,
            image: "b42-agent:test".into(),
            runs_dir: self.runs.path().into(),
        };
        run_step(
            &self.db.pool,
            &self.rt,
            &FakeToken("t".into()),
            &ClaudeAgent,
            &req,
        )
        .await
    }

    async fn run(&self, spec: StepSpec) -> Result<StepOutcome> {
        self.run_from(&self.url, spec).await
    }

    fn reproduce(&self, bug: i64) -> StepSpec {
        StepSpec::new(Step::Reproduce, bug, "reproduce it")
    }

    fn fix(&self, bug: i64) -> StepSpec {
        StepSpec::new(Step::Fix, bug, "fix it")
    }

    fn shape(&self) -> StepSpec {
        StepSpec::for_feature(Step::Shape, self.feature, "shape it")
    }

    async fn choose(&self) {
        first::choose(&self.db.pool, 2, None).await.unwrap();
    }

    /// The id of the chosen bug, if there is a choice.
    async fn choice(&self) -> Option<i64> {
        first::read(&self.db.pool).await.unwrap().map(|f| f.bug_id)
    }

    async fn run_rows(&self) -> i64 {
        sqlx::query_scalar("select count(*) from step_runs")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sql).execute(&self.db.pool).await.unwrap();
    }

    /// Replace every reading of the plan usage by one of `pct` percent.
    async fn usage(&self, pct: f64) {
        self.exec("delete from plan_usage_readings").await;
        b42_testdb::seed_usage_reading(&self.db.pool, pct).await;
    }

    async fn set_state(&self, bug: i64, state: &str) {
        sqlx::query("update bugs set state = $2 where id = $1")
            .bind(bug)
            .bind(state)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    fn assert_no_staging_left(&self) {
        let left: Vec<_> = std::fs::read_dir(self.runs.path())
            .map(|d| d.map(|e| e.unwrap().file_name()).collect())
            .unwrap_or_default();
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

#[tokio::test]
async fn f188_another_bugs_run_is_refused_and_leaves_no_run_row() {
    let w = world().await;
    w.choose().await;
    assert_refused(w.run(w.reproduce(w.other)).await);
    assert_refused(w.run(w.fix(w.other)).await);
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));
    w.assert_no_staging_left();
}

/// #442: the bug lane runs one step at a time per repository, so the chosen bug cannot start
/// while another bug's step runs there. Until that step ends, it holds no story run.
#[tokio::test]
async fn a_bug_put_first_holds_no_story_run_while_another_bugs_step_runs() {
    let w = world().await;
    w.exec(&format!(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ({}, 'fix', 'in-flight', 'running')",
        w.other
    ))
    .await;
    w.choose().await;
    let mut story = StepSpec::for_feature(Step::Build, w.feature, "build it");
    story.story_id = Some("F3.1".into());

    let res = w.run(story).await;
    assert!(
        res.is_ok(),
        "the story run was held: {:#}",
        res.err().unwrap()
    );
    assert_eq!(
        w.choice().await,
        Some(w.chosen),
        "a story run does not end the choice"
    );

    // The lane is free again: the chosen bug holds until its own step starts.
    w.exec("update step_runs set status = 'succeeded' where input_hash = 'in-flight'")
        .await;
    assert_refused(w.run(w.shape()).await);
}

#[tokio::test]
async fn f188_a_features_run_is_refused_and_leaves_no_run_row() {
    let w = world().await;
    w.choose().await;
    assert_refused(w.run(w.shape()).await);
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));
    w.assert_no_staging_left();
}

#[tokio::test]
async fn f188_another_run_is_refused_before_anything_is_cloned() {
    let w = world().await;
    w.choose().await;
    // A clone of this remote fails, so a refusal shows that none was tried.
    let gone = "file:///nonexistent/b42-no-remote.git";
    assert_refused(w.run_from(gone, w.reproduce(w.other)).await);
    assert_refused(w.run_from(gone, w.shape()).await);
    assert_eq!(w.run_rows().await, 0);
}

/// How many sessions of this test's schema wait for an advisory lock.
async fn lock_waiters(pool: &PgPool, schema: &str) -> i64 {
    sqlx::query_scalar(
        "select count(*) from pg_locks l join pg_stat_activity a on a.pid = l.pid \
         where a.application_name = $1 and l.locktype = 'advisory' and not l.granted",
    )
    .bind(schema)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn wait_for_waiters(pool: &PgPool, schema: &str, n: i64) {
    tokio::time::timeout(Duration::from_secs(30), async {
        while lock_waiters(pool, schema).await < n {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the run never waited for the plan window's lock");
}

/// Whether the run has cloned into its staging folder.
fn cloned(runs: &Path) -> bool {
    std::fs::read_dir(runs).is_ok_and(|d| {
        d.flatten().any(|e| {
            e.file_name().to_string_lossy().starts_with(".staging-")
                && e.path().join("work/f.txt").exists()
        })
    })
}

#[tokio::test]
async fn f188_a_choice_made_after_the_clone_is_seen_when_the_run_is_reserved() {
    let w = world().await;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&w.db.schema.url)
        .await
        .unwrap();
    let schema = w.db.schema.name.as_str();
    // Hold the plan window's lock and let the run pass it until it has cloned:
    // the next time it waits is for the reservation.
    let mut tx = pool.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let choose_at_the_reservation = async {
        loop {
            wait_for_waiters(&pool, schema, 1).await;
            if cloned(w.runs.path()) {
                break;
            }
            // Queue behind the run, then let the run have the lock once.
            let behind = pool.clone();
            let next = tokio::spawn(async move {
                let mut tx = behind.begin().await.unwrap();
                hold::lock(&mut tx).await.unwrap();
                tx
            });
            wait_for_waiters(&pool, schema, 2).await;
            tx.commit().await.unwrap();
            tx = next.await.unwrap();
        }
        sqlx::query("insert into bug_first (bug_id) values ($1)")
            .bind(w.chosen)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };
    let (res, ()) = tokio::join!(w.run(w.reproduce(w.other)), choose_at_the_reservation);
    assert_refused(res);
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));
    w.assert_no_staging_left();
}

#[tokio::test]
async fn f188_the_chosen_bugs_run_is_recorded_the_choice_is_gone_and_the_others_start() {
    let w = world().await;
    // A run already in flight is not touched. It takes the only bug slot, so the
    // chosen bug holds no feature run.
    w.exec("update repos set bug_cap = 1").await;
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, bug_slot) \
         values ($1, 'fix', 'in-flight', 'running', true)",
    )
    .bind(w.other)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.choose().await;
    w.run(w.shape()).await.unwrap();

    let out = w.run(w.reproduce(w.chosen)).await.unwrap();
    assert_eq!(out.status, "succeeded");
    let bug: i64 = sqlx::query_scalar("select bug_id from step_runs where id = $1")
        .bind(out.run_id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(bug, w.chosen);
    assert_eq!(w.choice().await, None, "the choice is gone");
    let in_flight: String =
        sqlx::query_scalar("select status from step_runs where input_hash = 'in-flight'")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(in_flight, "running");

    // One bug runs one step at a time (SYS-222): the run in flight ends first.
    w.exec("update step_runs set status = 'succeeded' where input_hash = 'in-flight'")
        .await;
    let other = w.run(w.reproduce(w.other).taking_bug_slot()).await.unwrap();
    let slot: bool = sqlx::query_scalar("select bug_slot from step_runs where id = $1")
        .bind(other.run_id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert!(slot, "the run took no bug slot");
    let again = StepSpec::for_feature(Step::Shape, w.feature, "shape it again");
    w.run(again).await.unwrap();
    assert_eq!(w.rt.starts(), 4);
}

#[tokio::test]
async fn f188_the_choice_is_deleted_in_the_transaction_that_records_the_run() {
    let w = world().await;
    w.choose().await;
    // With a choice that cannot be deleted, no run may be recorded either.
    w.exec(
        "create function keep_choice() returns trigger language plpgsql as \
         $$ begin raise exception 'the choice stays'; end $$",
    )
    .await;
    w.exec("create trigger keep_choice before delete on bug_first execute function keep_choice()")
        .await;
    let res = w.run(w.reproduce(w.chosen)).await;
    assert!(res.is_err(), "the run was recorded without the delete");
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));
}

#[tokio::test]
async fn f188_with_the_window_full_the_chosen_bug_is_refused_and_stays_chosen() {
    let w = world().await;
    w.choose().await;
    w.usage(90.0).await;
    let err = assert_refused(w.run(w.reproduce(w.chosen)).await);
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::UsageGuard { .. })
        ),
        "{err:#}"
    );
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));

    w.usage(10.0).await;
    w.run(w.reproduce(w.chosen)).await.unwrap();
    assert_eq!(w.choice().await, None);
}

#[tokio::test]
async fn f188_a_deploy_hold_refuses_the_chosen_bug_and_it_stays_chosen() {
    let w = world().await;
    w.choose().await;
    hold::set(&w.db.pool, "abc").await.unwrap();
    let err = assert_refused(w.run(w.reproduce(w.chosen)).await);
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::Held { sha }) if sha == "abc"
        ),
        "{err:#}"
    );
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 0));
    assert_eq!(w.choice().await, Some(w.chosen));

    hold::lift(&w.db.pool).await.unwrap();
    w.run(w.reproduce(w.chosen)).await.unwrap();
    assert_eq!(w.choice().await, None);
}

#[tokio::test]
async fn f188_a_usage_limit_refuses_the_chosen_bug_and_it_stays_chosen() {
    let w = world().await;
    w.choose().await;
    sqlx::query(
        "insert into step_runs \
             (bug_id, step, input_hash, status, exit_reason, ended_at, limit_reset_at) \
         values ($1, 'fix', 'limit', 'failed', 'usage-limit', now(), now() + interval '1 hour')",
    )
    .bind(w.other)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let err = assert_refused(w.run(w.reproduce(w.chosen)).await);
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::UsageLimit(_))
        ),
        "{err:#}"
    );
    assert_eq!((w.rt.starts(), w.run_rows().await), (0, 1));
    assert_eq!(w.choice().await, Some(w.chosen));

    w.exec("delete from step_runs where input_hash = 'limit'")
        .await;
    w.run(w.reproduce(w.chosen)).await.unwrap();
    assert_eq!(w.choice().await, None);
}

#[tokio::test]
async fn f188_a_reproducing_chosen_bug_holds_nothing_until_its_fix_is_ready() {
    let w = world().await;
    w.choose().await;
    w.set_state(w.chosen, "reproducing").await;
    w.run(w.reproduce(w.other)).await.unwrap();
    w.run(w.shape()).await.unwrap();
    assert_eq!(
        w.choice().await,
        Some(w.chosen),
        "another run does not end the choice"
    );

    // CI proved the test: the bug holds again, and its fix run ends the choice.
    w.set_state(w.chosen, "red").await;
    assert_refused(w.run(w.fix(w.other)).await);
    assert_eq!(w.run_rows().await, 2);
    w.run(w.fix(w.chosen)).await.unwrap();
    assert_eq!(w.choice().await, None);
    w.run(w.fix(w.other)).await.unwrap();
}
