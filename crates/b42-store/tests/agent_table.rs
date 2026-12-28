//! Bug #189: the settings and the `[agent]` table share one file. In a test program of its own:
//! the file is set once per process.

use b42_store::{settings, usage};

mod common;
use common::TestDb;

#[tokio::test]
async fn bug189_the_guard_reads_the_limit_from_a_file_with_an_agent_table() {
    let db = TestDb::migrated().await;
    let dir = std::env::temp_dir().join(format!("b42-agent-table-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    std::fs::write(
        &file,
        "usage_limit_percent = 85\n\n[agent.steps.test]\nagent = \"codex\"\n",
    )
    .unwrap();
    settings::enable_file(file);

    let mut tx = db.pool.begin().await.unwrap();
    let guard = usage::guard(&mut tx, 2.5, "test").await;
    let guard = guard.unwrap_or_else(|e| panic!("the guard cannot read the window: {e:#}"));
    assert_eq!(guard.window.limit, 0.85);
    drop(tx);

    std::fs::remove_dir_all(&dir).unwrap();
    db.drop().await;
}
