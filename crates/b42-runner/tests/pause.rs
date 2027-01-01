//! Story `runs` of feature #234 (SYS-171): no agent step run starts while
//! paused. The real `run_step` with a fake runtime.

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_runner::cli::StepRunArgs;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunRequest, RunnerError, Step, StepOutcome, StepSpec, run_step};
use b42_store::{hold, pause};
use common::{TestDb, fixture_lines, remote, test_db};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A clone of this remote fails, so a refusal shows that none was tried.
const GONE: &str = "file:///nonexistent/b42-no-remote.git";
const NOTE: &str = "weekly window at 98 %";

fn request(url: &str, runs: &Path, spec: StepSpec) -> RunRequest {
    RunRequest {
        spec,
        repo_url: url.into(),
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.into(),
    }
}

async fn run(
    db: &TestDb,
    rt: &FakeRuntime,
    url: &str,
    runs: &Path,
    spec: StepSpec,
) -> anyhow::Result<StepOutcome> {
    run_step(
        &db.pool,
        rt,
        &FakeToken("sk-test-secret".into()),
        &ClaudeAgent,
        &request(url, runs, spec),
    )
    .await
}

fn fix(db: &TestDb) -> StepSpec {
    StepSpec::new(Step::Fix, db.bug_id, "fix it")
}

/// Pause and give the text the refusal must have.
async fn paused(pool: &PgPool, note: Option<&str>) -> String {
    let p = pause::pause(pool, "alice", "cli", note).await.unwrap();
    format!(
        "bureau42 is paused since {}: {}",
        p.since,
        note.unwrap_or("no note")
    )
}

async fn resume(pool: &PgPool) {
    pause::resume(pool, "alice", "cli")
        .await
        .unwrap()
        .expect("it was paused");
}

/// The run was refused as `RunnerError::Paused` with exactly `text`.
fn assert_paused(res: anyhow::Result<StepOutcome>, text: &str) {
    let err = match res {
        Ok(o) => panic!("run {} started while paused", o.run_id),
        Err(e) => e,
    };
    let Some(refusal) = err.downcast_ref::<RunnerError>() else {
        panic!("not a RunnerError: {err:#}");
    };
    assert!(format!("{refusal:?}").starts_with("Paused"), "{refusal:?}");
    assert_eq!(err.to_string(), text);
}

async fn run_rows(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

fn assert_empty(runs: &Path) {
    let left: Vec<_> = std::fs::read_dir(runs)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn sys171_while_paused_there_is_no_run_row_and_nothing_is_cloned() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let text = paused(&db.pool, Some(NOTE)).await;

    assert_paused(run(&db, &rt, GONE, runs.path(), fix(&db)).await, &text);
    assert_paused(run(&db, &rt, &url, runs.path(), fix(&db)).await, &text);

    assert_eq!((rt.starts(), run_rows(&db).await), (0, 0));
    assert_empty(runs.path());
}

#[tokio::test]
async fn sys171_a_pause_without_a_note_refuses_with_no_note() {
    let db = test_db().await;
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let text = paused(&db.pool, None).await;
    assert!(text.ends_with(": no note"), "{text}");

    assert_paused(run(&db, &rt, GONE, runs.path(), fix(&db)).await, &text);
    assert_eq!((rt.starts(), run_rows(&db).await), (0, 0));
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
async fn sys171_a_pause_set_after_the_clone_is_seen_when_the_run_is_reserved() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&db.schema.url)
        .await
        .unwrap();
    let schema = db.schema.name.as_str();
    // Hold the plan window's lock and let the run pass it until it has cloned:
    // the next time it waits is for the reservation.
    let mut tx = pool.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let pause_at_the_reservation = async {
        loop {
            wait_for_waiters(&pool, schema, 1).await;
            if cloned(runs.path()) {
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
        sqlx::query(
            "insert into pauses (paused_at, paused_by, paused_via, note) \
             values (now(), 'alice', 'cli', $1)",
        )
        .bind(NOTE)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    };
    let (res, ()) = tokio::join!(
        run(&db, &rt, &url, runs.path(), fix(&db)),
        pause_at_the_reservation
    );
    let text = pause::current(&db.pool)
        .await
        .unwrap()
        .expect("paused")
        .text();

    assert_paused(res, &text);
    assert_eq!((rt.starts(), run_rows(&db).await), (0, 0));
    assert_empty(runs.path());
}

/// `b42 step run` connects and finds its runs dir by the environment, so it
/// runs in a child process of this test binary.
#[tokio::test]
async fn sys171_the_step_run_command_is_refused_with_exit_code_3() {
    const CHILD: &str = "B42_TEST_PAUSE_STEP_RUN_CHILD";
    if let Ok(dir) = std::env::var(CHILD) {
        let dir = Path::new(&dir);
        let args = StepRunArgs {
            agent: None,
            bug: std::fs::read_to_string(dir.join("bug"))
                .unwrap()
                .parse()
                .unwrap(),
            step: Step::Fix,
            repo_url: GONE.into(),
            base: "main".into(),
            prompt_file: dir.join("prompt.md"),
            pack_dir: dir.join("pack"),
            budget_tokens: 1000,
            model: None,
            effort: None,
            image: "b42-agent:test".into(),
            timeout_s: 30,
        };
        let code = b42_runner::cli::run(args, &ClaudeAgent).await;
        assert_eq!(code.expect("the command refuses"), 3);
        return;
    }
    let db = test_db().await;
    let dir = tempfile::tempdir().unwrap();
    let runs = dir.path().join("runs");
    std::fs::create_dir_all(dir.path().join("pack")).unwrap();
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(dir.path().join("prompt.md"), "fix it").unwrap();
    std::fs::write(dir.path().join("bug"), db.bug_id.to_string()).unwrap();
    let text = paused(&db.pool, Some(NOTE)).await;

    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "sys171_the_step_run_command_is_refused_with_exit_code_3",
            "--exact",
            "--nocapture",
        ])
        .env(CHILD, dir.path())
        .env("B42_DATABASE_URL", &db.schema.url)
        .env("B42_RUNS_DIR", &runs)
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    let said = String::from_utf8_lossy(&child.stderr);
    assert!(said.contains(&text), "{said}");
    assert_eq!(run_rows(&db).await, 0);
    assert_empty(&runs);
}

/// Pause from inside a container's start, where no `await` is possible.
fn pause_from_the_container(url: String) {
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let pool = PgPool::connect(&url).await.unwrap();
                pause::pause(&pool, "alice", "cli", Some(NOTE))
                    .await
                    .unwrap();
                pool.close().await;
            });
    })
    .join()
    .unwrap();
}

#[tokio::test]
async fn sys171_a_run_in_flight_finishes_and_no_further_one_starts() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(fixture_lines());
    let pause_url = db.schema.url.clone();
    rt.on_start = Some(Arc::new(move |_| {
        pause_from_the_container(pause_url.clone());
    }));

    let o = run(&db, &rt, &url, runs.path(), fix(&db)).await.unwrap();
    assert_eq!((o.status.as_str(), o.exit_reason), ("succeeded", None));
    assert_eq!(rt.kills(), 0);
    let status: String = sqlx::query_scalar("select status from step_runs where id = $1")
        .bind(o.run_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(status, "succeeded");

    let text = pause::current(&db.pool)
        .await
        .unwrap()
        .expect("paused while the run was in flight")
        .text();
    let next = StepSpec::new(Step::Fix, db.bug_id, "the next one");
    assert_paused(run(&db, &rt, &url, runs.path(), next).await, &text);
    assert_eq!((rt.starts(), run_rows(&db).await), (1, 1));
}

#[tokio::test]
async fn sys171_after_resume_the_same_request_runs() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let text = paused(&db.pool, Some(NOTE)).await;
    assert_paused(run(&db, &rt, &url, runs.path(), fix(&db)).await, &text);

    resume(&db.pool).await;
    let o = run(&db, &rt, &url, runs.path(), fix(&db)).await.unwrap();
    assert_eq!(o.status, "succeeded");
    assert_eq!((rt.starts(), run_rows(&db).await), (1, 1));
}

#[tokio::test]
async fn sys171_a_run_failed_before_the_pause_is_rerun_after_resume() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut failing = FakeRuntime::with_lines(fixture_lines());
    failing.exit_code = 1;
    let first = run(&db, &failing, &url, runs.path(), fix(&db))
        .await
        .unwrap();
    assert_eq!(first.status, "failed");

    // A rerun takes the error of the failed run as new input, as the lanes do.
    let mut again = fix(&db);
    again.prompt = "fix it\n\nThe previous attempt failed.".into();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let text = paused(&db.pool, Some(NOTE)).await;
    assert_paused(run(&db, &rt, &url, runs.path(), again.clone()).await, &text);
    assert_eq!((rt.starts(), run_rows(&db).await), (0, 1));

    resume(&db.pool).await;
    let o = run(&db, &rt, &url, runs.path(), again)
        .await
        .expect("the rerun is not refused as the same input");
    assert_eq!(o.status, "succeeded");
    assert_ne!(o.run_id, first.run_id);
    assert_eq!((rt.starts(), run_rows(&db).await), (1, 2));
}
