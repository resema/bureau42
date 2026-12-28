//! Bug #208: after the plan window resets nothing starts, and a reading many minutes old still
//! starts runs. The reader here is a fake `claude`; the real one is never called.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_agent_claude::plan_usage::PROGRAM_ENV;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunRequest, RunnerError, Step, StepOutcome, StepSpec, run_step_with_window};
use common::{TestDb, fixture_lines, remote, test_db_unread};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Set in the child process, the one that asks the fake `claude`.
const FAKE_DIR: &str = "B42_BUG208_FAKE_DIR";

/// Run `test` again in a child process that asks the fake (the environment of this process is
/// not changed).
fn with_fake(test: &str, body: impl AsyncFnOnce(&Path)) {
    if let Some(dir) = std::env::var_os(FAKE_DIR) {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(body(Path::new(&dir)));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude");
    std::fs::write(&claude, "#!/bin/sh\ncat \"$(dirname \"$0\")/usage.json\"\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env(PROGRAM_ENV, &claude)
        .env(FAKE_DIR, dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Make the fake answer with the week line and, when given, the session's share.
async fn fake_says(db: &TestDb, fake_dir: &Path, session_pct: Option<u32>) {
    let (session_reset, week_reset): (String, String) = sqlx::query_as(
        "select to_char(t + interval '2 hours', 'Mon FMDD \"at\" FMHH12:MIam'), \
                to_char(t + interval '3 days', 'Mon FMDD \"at\" FMHH12:MIam') \
         from (select now() at time zone 'Europe/Zurich' as t) z",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let session = session_pct.map_or_else(String::new, |pct| {
        format!(
            "Current session: {pct}% used · 2h 0m of 5h · resets {session_reset} (Europe/Zurich)\n"
        )
    });
    let result = format!(
        "You are currently using your subscription to power your Claude Code usage\n\n\
         {session}\
         Current week (all models): 28% used · day 5 of 7 · resets {week_reset} (Europe/Zurich)\n"
    );
    let json = serde_json::json!({"is_error": false, "result": result});
    std::fs::write(fake_dir.join("usage.json"), json.to_string()).unwrap();
}

/// Ask for a run; also how many containers were started.
async fn start_a_run(db: &TestDb) -> (anyhow::Result<StepOutcome>, usize) {
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let mut spec = StepSpec::new(Step::Reproduce, db.bug_id, "reproduce it");
    spec.pack.insert("bug.md".into(), "# the bug".into());
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let done = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
        2.5,
    )
    .await;
    (done, rt.starts())
}

#[test]
fn bug208_a_run_starts_when_the_new_window_has_no_session_yet() {
    with_fake(
        "bug208_a_run_starts_when_the_new_window_has_no_session_yet",
        async |fake_dir| {
            let db = test_db_unread().await;
            fake_says(&db, fake_dir, None).await;

            let (done, starts) = start_a_run(&db).await;
            done.expect("nothing of the new window is used, so the run starts");
            assert_eq!(starts, 1);
            let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
            assert_eq!(w.claude_pct, Some(0.0));
        },
    );
}

/// `ASSUMPTION`: 10 minutes is more than the "few minutes" a reading may start runs for.
#[test]
fn bug208_a_reading_of_minutes_ago_is_read_anew_before_a_run() {
    with_fake(
        "bug208_a_reading_of_minutes_ago_is_read_anew_before_a_run",
        async |fake_dir| {
            let db = test_db_unread().await;
            fake_says(&db, fake_dir, Some(100)).await;
            sqlx::query(
                "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
                 values (now() - interval '10 minutes', 62, now() + interval '2 hours')",
            )
            .execute(&db.pool)
            .await
            .unwrap();

            let (done, starts) = start_a_run(&db).await;
            assert_eq!(starts, 0, "the window is full by now");
            let why = done.expect_err("the run is refused");
            assert!(
                matches!(
                    why.downcast_ref::<RunnerError>(),
                    Some(RunnerError::UsageGuard { .. })
                ),
                "{why:#}"
            );
        },
    );
}
