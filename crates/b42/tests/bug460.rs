//! Bug #460: `b42 auto replay` is not a command (F179 story `replay`, SYS-177).
//!
//! The one item of the span is a `stuck` item answered `ok`: the replay counts it and
//! runs no agent, so the built binary needs neither Docker nor GitHub.

use b42_testdb::TestSchema;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::process::{Command, Output};

const SINCE: &str = "2026-12-30T00:00:00Z";
const UNTIL: &str = "2027-01-01T00:00:00Z";

async fn schema_with_a_stuck_item(tag: &str) -> (TestSchema, PgPool) {
    let schema = TestSchema::create(&format!("bug460_{tag}")).await;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query(
        "insert into inbox_items (kind, subject, title, body, options, answer, answered_by, \
         answered_at) values ('stuck', 'demo#7', 'a title', 'a body', '{ok}', 'ok', 'owner', \
         '2026-12-31T12:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    (schema, pool)
}

fn replay(schema: &TestSchema, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["auto", "replay", "--since", SINCE, "--until", UNTIL])
        .args(more)
        .env("B42_DATABASE_URL", &schema.url)
        .output()
        .unwrap()
}

#[tokio::test]
async fn bug460_auto_replay_replays_the_span_and_prints_the_report() {
    let (schema, pool) = schema_with_a_stuck_item("report").await;

    let o = replay(&schema, &[]);

    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let report = String::from_utf8(o.stdout).unwrap();
    assert!(report.contains("stuck, counted and not run: 1"), "{report}");
    pool.close().await;
}

#[tokio::test]
async fn bug460_auto_replay_exits_with_1_when_the_bar_is_missed() {
    let (schema, pool) = schema_with_a_stuck_item("bar").await;

    // No item was judged, so the share of same or safer is 0 %.
    let o = replay(&schema, &["--bar", "90"]);

    assert_eq!(o.status.code(), Some(1), "{o:?}");
    let report = String::from_utf8(o.stdout).unwrap();
    assert!(report.contains("same or safer: 0.0%"), "{report}");
    pool.close().await;
}
