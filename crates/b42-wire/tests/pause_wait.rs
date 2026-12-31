//! Story `runs` of feature #234 (SYS-171): a run refused by the pause is a wait
//! of the lanes, and the daemon's log lines print the wait's own text.

mod common;

use async_trait::async_trait;
use b42_agent_claude::ClaudeAgent;
use b42_bug::fakes::Fake;
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use b42_feature::fakes::FakeDesign;
use b42_feature::{FeatureLane, store};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_store::pause;
use b42_wire::agent::AgentRunner;
use common::*;
use std::sync::Arc;
use std::time::Duration;

const NOTE: &str = "weekly window at 98 %";

struct World {
    db: TestDb,
    repo: i64,
    bug: i64,
    root: std::path::PathBuf,
    base: String,
}

/// A repository with one recorded bug, its remote and a current usage reading.
async fn world(name: &str) -> World {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let bug: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, body, state) \
         values ($1, 7, 't', 'b', 'recorded') returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let root = tmp(name);
    let (base, _bare, _clone) = remote_and_clone(&root);
    World {
        db,
        repo,
        bug,
        root,
        base,
    }
}

fn agent(w: &World, rt: FakeRuntime) -> AgentRunner<FakeRuntime, FakeToken> {
    AgentRunner {
        pool: w.db.pool.clone(),
        runtime: rt,
        tokens: FakeToken("sk-test-secret".into()),
        agent: Arc::new(ClaudeAgent),
        image: "img".into(),
        runs_dir: w.root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(60),
        git_base: w.base.clone(),
    }
}

async fn paused(w: &World) -> String {
    pause::pause(&w.db.pool, "alice", "cli", Some(NOTE))
        .await
        .unwrap()
        .text()
}

async fn resume(w: &World) {
    pause::resume(&w.db.pool, "alice", "cli")
        .await
        .unwrap()
        .expect("it was paused");
}

async fn count(w: &World, table: &str) -> i64 {
    sqlx::query_scalar(&format!("select count(*) from {table}"))
        .fetch_one(&w.db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn sys171_a_run_refused_by_the_pause_is_a_wait_with_the_pauses_text() {
    let w = world("pause-wait").await;
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    let req = StepRequest {
        repo: RepoRef {
            id: w.repo,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        },
        step: Step::Reproduce,
        bug_id: w.bug,
        story_id: None,
        prompt: "write a test".into(),
        context_pack: vec![("issue.md".into(), "Bug #7".into())],
        base_branch: "main".into(),
        merge_branch: None,
        handoff: None,
    };
    let text = paused(&w).await;

    let err = match agent(&w, rt.clone()).execute(&req).await {
        Ok(res) => panic!("expected a wait, got {:?}", res.status),
        Err(e) => e,
    };
    let wait = err
        .downcast_ref::<PlanWindowHeld>()
        .unwrap_or_else(|| panic!("not a wait: {err:#}"));
    assert_eq!(wait.0, text);
    assert_eq!(rt.starts(), 0);
    assert_eq!(count(&w, "step_runs").await, 0);
    assert_eq!(count(&w, "inbox_items").await, 0);
    w.db.drop().await;
}

/// The real runner behind the lane's port.
struct Real(AgentRunner<FakeRuntime, FakeToken>);

#[async_trait]
impl StepRunner for Real {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        self.0.execute(req).await
    }
}

fn bug_lane(w: &World, runner: Arc<dyn StepRunner>) -> Lane {
    let fake = Arc::new(Fake::default());
    fake.with(|s| s.config = Some("test = \"uv run pytest\"\n".into()));
    Lane::new(
        w.db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner,
            queue: fake.clone(),
            inbox: fake,
        },
    )
}

async fn bug_row(w: &World) -> (String, i32, String) {
    sqlx::query_as("select state, retries, coalesce(detail, '') from bugs where id = $1")
        .bind(w.bug)
        .fetch_one(&w.db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn sys171_the_lanes_rerun_of_a_failed_run_waits_and_runs_after_resume() {
    let w = world("pause-rerun").await;
    let rt = FakeRuntime {
        exit_code: 1,
        ..Default::default()
    };
    let lane = bug_lane(&w, Arc::new(Real(agent(&w, rt.clone()))));

    // The run fails; the lane keeps one automatic rerun for the next tick.
    lane.tick(w.bug).await.unwrap();
    let before = bug_row(&w).await;
    assert_eq!((before.0.as_str(), before.1), ("recorded", 1));
    assert_eq!(rt.starts(), 1);

    let text = paused(&w).await;
    for _ in 0..2 {
        let err = match lane.tick(w.bug).await {
            Ok(o) => panic!("the rerun did not wait: {o:?}"),
            Err(e) => e,
        };
        let wait = err
            .downcast_ref::<PlanWindowHeld>()
            .unwrap_or_else(|| panic!("not a wait: {err:#}"));
        assert_eq!(wait.0, text);
    }
    assert_eq!(bug_row(&w).await, before, "no retry is used up");
    assert_eq!((rt.starts(), count(&w, "step_runs").await), (1, 1));

    resume(&w).await;
    lane.tick(w.bug).await.unwrap();
    assert_eq!(rt.starts(), 2, "the rerun starts");
    let failed: i64 = sqlx::query_scalar(
        "select count(*) from step_runs where status = 'failed' and exit_reason = 'agent-error'",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(failed, 2);
    let after = bug_row(&w).await;
    assert!(!after.2.contains("same input"), "{after:?}");
    w.db.drop().await;
}

const WAIT: &str = "bureau42 is paused since 2026-01-02 03:04: weekly window at 98 %";

/// Every run waits, as the runner says it while paused.
struct Waits;

#[async_trait]
impl StepRunner for Waits {
    async fn run(&self, _: &StepRequest) -> anyhow::Result<StepResult> {
        Err(PlanWindowHeld(WAIT.into()).into())
    }
}

/// What the test `name` of this binary writes to stderr as a child process
/// with `child` set: the log lines cannot be read from inside.
fn log_of(name: &str, child: &str) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(child, "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Every line about `subject` prints the wait's text and no plan window.
fn assert_wait_lines(log: &str, subject: &str) {
    let lines: Vec<&str> = log.lines().filter(|l| l.starts_with(subject)).collect();
    assert!(!lines.is_empty(), "no line about {subject:?} in:\n{log}");
    for line in lines {
        assert!(line.contains(WAIT), "{line}");
        assert!(!line.contains("plan window:"), "{line}");
        assert!(!line.contains("for the plan window"), "{line}");
    }
}

#[tokio::test]
async fn sys171_the_bug_lanes_log_line_prints_the_waits_text_and_no_plan_window() {
    const CHILD: &str = "B42_TEST_PAUSE_BUG_LOG_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let log = log_of(
            "sys171_the_bug_lanes_log_line_prints_the_waits_text_and_no_plan_window",
            CHILD,
        );
        assert_wait_lines(&log, "b42d: bug ");
        return;
    }
    let w = world("pause-bug-log").await;
    let lane = bug_lane(&w, Arc::new(Waits));
    b42_wire::daemon::run_lane(&w.db.pool, &lane, w.repo)
        .await
        .unwrap();
    w.db.drop().await;
}

#[tokio::test]
async fn sys171_the_feature_lanes_log_line_prints_the_waits_text_and_no_plan_window() {
    const CHILD: &str = "B42_TEST_PAUSE_FEATURE_LOG_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let log = log_of(
            "sys171_the_feature_lanes_log_line_prints_the_waits_text_and_no_plan_window",
            CHILD,
        );
        assert_wait_lines(&log, "b42d: feature ");
        return;
    }
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/demo").await;
    store::insert_new(&db.pool, repo, 24, "t", "b")
        .await
        .unwrap();
    // A started `idea` is ticked, and its Shape run is asked for.
    sqlx::query("update features set started_at = now() where repo_id = $1")
        .bind(repo)
        .execute(&db.pool)
        .await
        .unwrap();
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let lane = FeatureLane::new(
        db.pool.clone(),
        b42_feature::Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: Arc::new(Waits),
            inbox: design.clone(),
            host: design,
            queue: fake,
        },
    );
    b42_wire::features::run_lane(&db.pool, &lane, repo)
        .await
        .unwrap();
    db.drop().await;
}
