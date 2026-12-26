//! The pattern of an acceptance test; no feature's file (those are `f<n>.rs`). One test per
//! scenario, named after it, with its Given, When and Then: a schema of its own from
//! `b42_testdb` (`B42_TEST_DATABASE_URL`, run `b42-postgres` first in the agent image), the
//! built `b42` as a user runs it, and assertions on what it prints.

mod common;

use b42_testdb::TestSchema;
use common::b42;

#[tokio::test]
async fn an_empty_database_is_migrated_and_then_has_an_empty_inbox() {
    // Given an empty database
    let db = TestSchema::create("acceptance").await;
    let home = tempfile::tempdir().unwrap();
    // When the owner migrates it
    let out = b42(&["migrate"], &db.url, home.path());
    // Then it says so, and no item waits
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "migrated");
    let pool = b42_store::connect(&db.url).await.unwrap();
    let items: i64 = sqlx::query_scalar("select count(*) from inbox_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(items, 0);
}
