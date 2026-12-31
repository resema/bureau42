//! Acceptance of feature #188, "Start a chosen bug first": the scenarios of
//! its demo that need the key `s` in the Plan tab.

mod common;

use anyhow::{Result, bail};
use b42_agent_claude::ClaudeAgent;
use b42_board::db::{load_board, load_plan};
use b42_board::model::{App, Key};
use b42_board::plan::{PlanApp, Writer};
use b42_board::render::frame_text;
use b42_board::tui::{Pane, SelectedPane};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, Step, StepSpec, run_step};
use b42_store::first;
use b42_testdb::{TestSchema, seed_usage_reading};
use common::b42;
use sqlx::PgPool;
use std::path::Path;
use std::process::Command;
use tokio::runtime::{Handle, Runtime};

/// The writer of the pane, calling what `b42 bug start` calls.
struct PaneWriter {
    pool: PgPool,
    runtime: Handle,
}

impl Writer for PaneWriter {
    fn earlier(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn later(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn park(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn release(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn add(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn move_to(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn remove(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn new_milestone(&mut self, _: &str, _: &str) -> Result<()> {
        bail!("not part of this demo")
    }
    fn new_idea(&mut self, _: Option<i64>, _: Option<i64>, _: &str) -> Result<()> {
        bail!("not part of this demo")
    }
    fn start_bug(&mut self, issue: i32, repo: &str) -> Result<()> {
        self.runtime
            .block_on(first::choose(&self.pool, issue, Some(repo)))
            .map(|_| ())
    }
}

/// A migrated database with the repository `demo`, its recorded bugs #1 and #2
/// and a reading of `pct` percent of the plan window.
async fn given(pct: f64) -> (TestSchema, PgPool) {
    let db = TestSchema::create("f188").await;
    let pool = b42_store::connect(&db.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/demo')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, n, 'bug ' || n, 'recorded' from repos, generate_series(1, 2) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    seed_usage_reading(&pool, pct).await;
    (db, pool)
}

/// The Plan tab: its pane `plan-selected` on the stored data.
fn plan_tab(runtime: &Runtime, pool: &PgPool) -> SelectedPane {
    let view = runtime.block_on(load_plan(pool)).unwrap();
    SelectedPane(PlanApp::new(view).with_writer(Box::new(PaneWriter {
        pool: pool.clone(),
        runtime: runtime.handle().clone(),
    })))
}

/// Select #2 in the list `bugs` and press `s`.
fn select_2_and_press_s(pane: &mut SelectedPane) {
    for _ in 0..10 {
        if pane.0.selected_bug().is_some_and(|b| b.issue == 2) {
            break;
        }
        Pane::key(pane, Key::Down);
    }
    assert_eq!(pane.0.selected_bug().map(|b| b.issue), Some(2));
    assert!(!Pane::key(pane, Key::Char('s')));
    assert_eq!(pane.0.notice(), None);
}

/// The issue numbers of the bugs put first.
async fn choice(pool: &PgPool) -> Vec<i32> {
    sqlx::query_scalar("select b.issue_number from bug_first f join bugs b on b.id = f.bug_id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// `b42 board`, loaded and drawn.
async fn board(pool: &PgPool) -> String {
    frame_text(&App::new(load_board(pool).await.unwrap()), 80, 20)
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// Run the reproduce step of `bug` with a fake container runtime.
async fn start_reproduce(pool: &PgPool, bug: i64) {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("f.txt"), "v1").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "c1"]);

    let lines = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../b42-runner/tests/fixtures/spike_usage.stream.jsonl"
    ))
    .unwrap();
    let rt = FakeRuntime::with_lines(lines.lines().map(str::to_owned).collect());

    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Reproduce, bug, "reproduce it");
    spec.mode = RunMode::Headless;
    let req = RunRequest {
        spec,
        repo_url: format!("file://{}", repo.path().display()),
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let out = run_step(pool, &rt, &FakeToken("t".into()), &ClaudeAgent, &req)
        .await
        .unwrap();
    assert_eq!(out.status, "succeeded");
    assert_eq!(rt.starts(), 1);
}

#[test]
fn f188_a_key_in_the_plan_tab_puts_2_first_as_bug_start_2_does() {
    // Given the Plan tab and recorded bugs #1 and #2
    let runtime = Runtime::new().unwrap();
    let (_db, pool) = runtime.block_on(given(10.0));
    let (other_db, other) = runtime.block_on(given(10.0));
    let mut pane = plan_tab(&runtime, &pool);
    // When the owner selects #2 in the list `bugs` and presses `s`
    select_2_and_press_s(&mut pane);
    // Then #2 is first, as after `b42 bug start 2`
    let home = tempfile::tempdir().unwrap();
    let out = b42(&["bug", "start", "2"], &other_db.url, home.path());
    assert!(out.status.success(), "{out:?}");
    assert_eq!(runtime.block_on(choice(&pool)), [2]);
    assert_eq!(runtime.block_on(choice(&other)), [2]);
    // And the mark is the same.
    let marked = |pool: &PgPool| -> Vec<(i32, bool)> {
        let view = runtime.block_on(load_plan(pool)).unwrap();
        view.bugs.iter().map(|b| (b.issue, b.chosen)).collect()
    };
    assert_eq!(marked(&pool), [(1, false), (2, true)]);
    assert_eq!(marked(&pool), marked(&other));
}

#[test]
fn f188_the_board_names_it_until_it_starts() {
    // Given bug #2 was put first and no run may start yet
    let runtime = Runtime::new().unwrap();
    let (_db, pool) = runtime.block_on(given(90.0));
    select_2_and_press_s(&mut plan_tab(&runtime, &pool));
    runtime.block_on(async {
        // When the owner looks at `b42 board`
        let text = board(&pool).await;
        // Then the board names #2 as first
        assert!(text.contains("first: demo#2, waits for"), "{text}");

        // When the owner lets the step of #2 start
        sqlx::query("delete from plan_usage_readings")
            .execute(&pool)
            .await
            .unwrap();
        seed_usage_reading(&pool, 10.0).await;
        let bug: i64 = sqlx::query_scalar("select id from bugs where issue_number = 2")
            .fetch_one(&pool)
            .await
            .unwrap();
        start_reproduce(&pool, bug).await;

        // Then after the start it no longer does
        let runs: Vec<(i64, String)> = sqlx::query_as("select bug_id, step from step_runs")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(runs, [(bug, "reproduce".to_owned())]);
        let text = board(&pool).await;
        assert!(!text.contains("first:"), "{text}");
    });
}
