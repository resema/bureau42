//! Bug #145: with an expired reading the guard judges by an estimate of the usage instead of
//! reading it. The reader here is a fake `claude` on `PATH`; the real one is never called.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunRequest, Step, StepSpec, run_step_with_window};
use common::{fixture_lines, remote, test_db};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const TEST: &str = "bug145_an_expired_reading_is_read_anew_and_the_estimate_holds_nothing";
/// Set in the child process, the one that has the fake `claude` on its `PATH`.
const FAKE_DIR: &str = "B42_BUG145_FAKE_DIR";

/// Run this test again in a child process with the fake first on `PATH` (the environment of
/// this process is not changed).
#[test]
fn bug145_an_expired_reading_is_read_anew_and_the_estimate_holds_nothing() {
    if let Some(dir) = std::env::var_os(FAKE_DIR) {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(a_run_starts(Path::new(&dir)));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude");
    std::fs::write(&claude, "#!/bin/sh\ncat \"$(dirname \"$0\")/usage.json\"\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(dir.path().to_path_buf()).chain(std::env::split_paths(&path)),
    )
    .unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([TEST, "--exact", "--nocapture"])
        .env("PATH", path)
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

async fn a_run_starts(fake_dir: &Path) {
    let db = test_db().await;

    // What the fake says: 10 % used. The reset times are ahead of now.
    let (session_reset, week_reset): (String, String) = sqlx::query_as(
        "select to_char(t + interval '2 hours', 'Mon FMDD \"at\" FMHH12:MIam'), \
                to_char(t + interval '3 days', 'Mon FMDD \"at\" FMHH12:MIam') \
         from (select now() at time zone 'Europe/Zurich' as t) z",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let result = format!(
        "You are currently using your subscription to power your Claude Code usage\n\n\
         Current session: 10% used · 2h 0m of 5h · resets {session_reset} (Europe/Zurich)\n\
         Current week (all models): 28% used · day 5 of 7 · resets {week_reset} (Europe/Zurich)\n"
    );
    let json = serde_json::json!({
        "type": "result", "subtype": "success", "is_error": false, "result": result,
    });
    std::fs::write(fake_dir.join("usage.json"), json.to_string()).unwrap();

    // The last reading is older than 30 minutes; its window has not reset.
    sqlx::query(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
         values (now() - interval '31 minutes', 6, now() + interval '2 hours')",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    // The runs of the last five hours add up to 267 % of the window of 2.5 pu.
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage, started_at) \
         values ($1, 'fix', 'earlier', 'succeeded', 6.675, now() - interval '1 hour')",
    )
    .bind(db.bug_id)
    .execute(&db.pool)
    .await
    .unwrap();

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
    run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
        2.5,
    )
    .await
    .expect("the actual usage is 10 %, so the run starts");
    assert_eq!(rt.starts(), 1);

    // The figure read is recorded as the readings of runs are.
    let newest: Option<f64> = sqlx::query_scalar(
        "select five_hour_pct::float8 from plan_usage_readings order by at desc, id desc limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(newest, Some(10.0));
}
