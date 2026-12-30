//! #233: the usage guard holds on either window, the 5 h or the seven day one.
//! In a test program of its own: the settings file is set once per process.

use b42_store::settings;
use b42_store::usage::{self, RawLimit, Reading};

mod common;
use common::TestDb;

#[tokio::test]
async fn issue233_the_seven_day_window_at_the_limit_holds_new_runs() {
    let db = TestDb::migrated().await;
    let dir = std::env::temp_dir().join(format!("b42-bug233-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    std::fs::write(&file, "usage_limit_percent = 95\n").unwrap();
    settings::enable_file(file);

    let now = usage::db_now(&mut db.pool.acquire().await.unwrap())
        .await
        .unwrap();
    let reading = Reading {
        at: now,
        five_hour: Some(RawLimit {
            pct: 2.0,
            resets_at: now + 3600,
        }),
        seven_day: Some(RawLimit {
            pct: 96.0,
            resets_at: now + 86_400,
        }),
    };
    usage::record_reading(&db.pool, None, &reading)
        .await
        .unwrap();

    let w = usage::plan_window(&db.pool, 2.5).await.unwrap();
    let week = w.seven_day.clone().expect("the seven day window is read");
    assert!(w.held(), "{w:?}");
    // The hold ends when the seven day window resets, not the 5 h one.
    assert_eq!(w.frees_at, Some(week.frees_at), "{w:?}");

    let mut tx = db.pool.begin().await.unwrap();
    let g = usage::guard(&mut tx, 2.5, "fix").await.unwrap();
    assert!(g.held(), "{g:?}");
    drop(tx);

    std::fs::remove_dir_all(&dir).unwrap();
    db.drop().await;
}
