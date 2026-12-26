//! The settings file (SYS-38). In a test program of its own: the file is set once per process.

use b42_store::settings;
use b42_store::usage::{self, RawLimit, Reading};

mod common;
use common::TestDb;

#[tokio::test]
async fn sys38_the_settings_file_sets_the_limit_and_counts_at_once() {
    let db = TestDb::migrated().await;
    let dir = std::env::temp_dir().join(format!("b42-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    settings::enable_file(file.clone());

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let reading = Reading {
        at: now,
        five_hour: Some(RawLimit {
            pct: 90.0,
            resets_at: now + 3600,
        }),
        seven_day: None,
    };
    usage::record_reading(&db.pool, None, &reading)
        .await
        .unwrap();
    let held = async || {
        let mut tx = db.pool.begin().await.unwrap();
        usage::guard(&mut tx, 2.5, "fix").await.map(|g| g.held())
    };

    // No file: the default of 85 %.
    assert!(held().await.unwrap());
    std::fs::write(&file, "usage_limit_percent = 95\n").unwrap();
    assert!(!held().await.unwrap());
    assert_eq!(usage::plan_window(&db.pool, 2.5).await.unwrap().limit, 0.95);

    // A run in flight needs its room under 95 %, and none at 100 %.
    sqlx::query(
        "with r as (insert into repos (name, github) values ('demo', 'o/demo') returning id), \
              b as (insert into bugs (repo_id, issue_number, title, body, state) \
                    select id, 1, 't', '', 'red' from r returning id) \
         insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'fix', 'a', 'running' from b",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    assert!(held().await.unwrap());
    std::fs::write(&file, "usage_limit_percent = 100\n").unwrap();
    assert!(!held().await.unwrap());

    // Not valid: no silent default.
    std::fs::write(&file, "usage_limit_percent = 1000\n").unwrap();
    let e = format!("{:#}", held().await.unwrap_err());
    assert!(e.contains("config.toml") && e.contains("1 to 100"), "{e}");

    std::fs::remove_dir_all(&dir).unwrap();
    db.drop().await;
}
