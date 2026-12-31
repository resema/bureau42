//! `b42 status --line` while paused (SYS-175), through the built binary, one private schema
//! per test. The binary runs with `TZ=Asia/Tokyo`, nine hours ahead of UTC all year, so the
//! expected times are fixed.

use b42_store::pause;
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::process::Command;

struct Env {
    pool: PgPool,
    schema: TestSchema,
    url: String,
}

impl Env {
    async fn new() -> Env {
        let schema = TestSchema::create("status_pause").await;
        let url = schema.url.clone();
        let pool = b42_store::connect(&url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env { pool, schema, url }
    }

    /// Pause as the command does, with the pause begun at 2026-01-02 23:04:05 UTC.
    async fn pause(&self, note: Option<&str>) {
        pause::pause(&self.pool, "alice", "cli", note)
            .await
            .unwrap();
        sqlx::query(
            "update pauses set paused_at = '2026-01-02 23:04:05+00' where resumed_at is null",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn resume(&self) {
        pause::resume(&self.pool, "alice", "cli")
            .await
            .unwrap()
            .unwrap();
    }

    /// What `b42 status --line` prints.
    fn line(&self) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(["status", "--line"])
            .env("B42_DATABASE_URL", &self.url)
            .env("TZ", "Asia/Tokyo")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

/// The line of an empty database with a stale daemon and the given note part.
fn paused_line(note: &str) -> String {
    format!(
        "daemon ○ stale · paused since 2026-01-03 08:04: {note} · 0 need you · \
         0 shipped 0.00 pu\n"
    )
}

#[tokio::test]
async fn sys175_while_paused_the_line_says_since_when_and_why_after_the_daemon() {
    let e = Env::new().await;
    e.pause(Some("weekly window at 98 %")).await;
    assert_eq!(e.line(), paused_line("weekly window at 98 %"));
    b42_store::heartbeat::beat(&e.pool).await.unwrap();
    assert_eq!(
        e.line(),
        "daemon ● · paused since 2026-01-03 08:04: weekly window at 98 % · 0 need you · \
         0 shipped 0.00 pu\n"
    );
    e.drop().await;
}

#[tokio::test]
async fn sys175_a_pause_without_a_note_says_no_note() {
    let e = Env::new().await;
    e.pause(None).await;
    assert_eq!(e.line(), paused_line("no note"));
    e.drop().await;
}

#[tokio::test]
async fn sys175_a_long_note_is_cut_at_40_characters() {
    let e = Env::new().await;
    // 40 characters, more than 40 bytes: shown whole.
    let fits = "ä".repeat(10) + "abcdefghijklmnopqrstuvwxyz0123";
    assert_eq!(fits.chars().count(), 40);
    e.pause(Some(&fits)).await;
    assert_eq!(e.line(), paused_line(&fits));
    // One more: 39 characters of the note and `…`, 40 in all.
    let long = format!("{fits}4");
    e.pause(Some(&long)).await;
    let cut = "ä".repeat(10) + "abcdefghijklmnopqrstuvwxyz012…";
    assert_eq!(cut.chars().count(), 40);
    assert_eq!(e.line(), paused_line(&cut));
    // Much longer: cut at the same place.
    e.pause(Some(&(long + &" and more".repeat(20)))).await;
    assert_eq!(e.line(), paused_line(&cut));
    e.drop().await;
}

#[tokio::test]
async fn sys175_after_resume_the_line_no_longer_says_paused() {
    let e = Env::new().await;
    e.pause(Some("weekly window at 98 %")).await;
    assert_eq!(e.line(), paused_line("weekly window at 98 %"));
    e.resume().await;
    assert_eq!(
        e.line(),
        "daemon ○ stale · 0 need you · 0 shipped 0.00 pu\n"
    );
    e.drop().await;
}
