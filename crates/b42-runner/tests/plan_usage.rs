//! SYS-38: a read of the plan usage that fails starts no run, keeps its reason and is tried
//! again. The reader is a fake `claude`; the real one is never called.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_agent_claude::plan_usage::PROGRAM_ENV;
use b42_runner::plan_usage::{Refresh, refresh};
use common::test_db_unread;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const TEST: &str = "sys38_a_failed_read_keeps_its_reason_and_is_tried_again";
/// Set in the child process, the one that asks the fake.
const FAKE_DIR: &str = "B42_USAGE_FAKE_DIR";
/// Fails until there is a `usage.json` next to it.
const FAKE: &str = "#!/bin/sh\ncat \"$(dirname \"$0\")/usage.json\" 2>/dev/null && exit 0\n\
                    echo 'not logged in' >&2\nexit 1\n";

/// Run this test again in a child process that asks the fake.
#[test]
fn sys38_a_failed_read_keeps_its_reason_and_is_tried_again() {
    if let Some(dir) = std::env::var_os(FAKE_DIR) {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(read_twice(Path::new(&dir)));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude");
    std::fs::write(&claude, FAKE).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([TEST, "--exact", "--nocapture"])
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

async fn read_twice(fake_dir: &Path) {
    let db = test_db_unread().await;
    let failed = refresh(&db.pool, &ClaudeAgent).await.unwrap();
    assert!(
        matches!(&failed, Refresh::Failed(why) if why.ends_with("not logged in")),
        "{failed:?}"
    );
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!(w.claude_pct, None);
    assert!(w.unread.unwrap().ends_with("not logged in"));

    // The claude of the next try works; it is not asked for a minute.
    let reset: String = sqlx::query_scalar(
        "select to_char((now() at time zone 'UTC') + interval '2 hours', \
                        'Mon FMDD \"at\" FMHH12:MIam')",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let result = format!("Current session: 0% used · resets {reset} (UTC)\n");
    let json = serde_json::json!({"is_error": false, "result": result});
    std::fs::write(fake_dir.join("usage.json"), json.to_string()).unwrap();
    assert_eq!(
        refresh(&db.pool, &ClaudeAgent).await.unwrap(),
        Refresh::NotDue
    );

    sqlx::query("update plan_usage_readings set at = at - interval '61 seconds'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        refresh(&db.pool, &ClaudeAgent).await.unwrap(),
        Refresh::Read
    );
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.claude_pct, w.unread), (Some(0.0), None));
    // The reading is current: nothing more is asked.
    assert_eq!(
        refresh(&db.pool, &ClaudeAgent).await.unwrap(),
        Refresh::NotDue
    );
}
