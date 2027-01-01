//! `pause::carry_over`: what a rollback with a restore takes along (arc42 06 "A deploy during
//! a pause", SYS-170). Each side is a schema of its own, as the two databases of a rollback are.

mod common;
use common::TestDb;

use b42_store::pause;

/// Every column the migrations give `pauses`.
const COLUMNS: &str =
    "id, paused_at, paused_by, paused_via, note, resumed_at, resumed_by, resumed_via";

async fn rows(db: &TestDb) -> String {
    sqlx::query_scalar(&format!(
        "select coalesce(json_agg(p order by id), '[]')::text \
         from (select {COLUMNS} from pauses) p"
    ))
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

async fn carry(from: &TestDb, to: &TestDb) -> anyhow::Result<()> {
    let mut from = from.pool.acquire().await?;
    let mut to = to.pool.acquire().await?;
    pause::carry_over(&mut from, &mut to).await
}

/// The id that the next pause of `db` gets. It takes that id.
async fn next_id(db: &TestDb) -> i64 {
    sqlx::query_scalar("select nextval(pg_get_serial_sequence('pauses', 'id'))")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

/// An ended pause and an open one, with ids that are not the first two, and a sequence that is
/// ahead of them, as after a `pause` while paused.
async fn two_pauses(db: &TestDb) {
    db.exec(
        "insert into pauses (id, paused_at, paused_by, paused_via, note, resumed_at, \
         resumed_by, resumed_via) values (4, '2026-01-02 03:04:05.123456+00', 'alice', 'cli', \
         null, '2026-01-02 04:00:00+00', 'bob', 'board')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into pauses (id, paused_at, paused_by, paused_via, note) values \
         (7, '2026-01-03 05:06:07+00', 'carol', 'board', 'weekly \"window\" at 98 %, it''s full')",
    )
    .await
    .unwrap();
    db.exec("select setval(pg_get_serial_sequence('pauses', 'id'), 9)")
        .await
        .unwrap();
}

/// What the backup held: a pause that was still open then.
async fn stale_pause(db: &TestDb) {
    pause::pause(&db.pool, "dave", "cli", Some("at the backup"))
        .await
        .unwrap();
}

#[tokio::test]
async fn sys170_carry_over_replaces_the_pauses_with_their_ids_and_sequence() {
    let (from, to) = (TestDb::migrated().await, TestDb::migrated().await);
    two_pauses(&from).await;
    stale_pause(&to).await;
    let want = rows(&from).await;

    carry(&from, &to).await.unwrap();
    assert_eq!(rows(&to).await, want);
    assert_eq!(rows(&from).await, want, "the source is only read");

    // A run that died copies again.
    carry(&from, &to).await.unwrap();
    assert_eq!(rows(&to).await, want);
    assert_eq!(next_id(&to).await, 10, "the sequence of `from`");

    from.drop().await;
    to.drop().await;
}

#[tokio::test]
async fn sys170_carry_over_of_no_pause_leaves_none() {
    let (from, to) = (TestDb::migrated().await, TestDb::migrated().await);
    stale_pause(&to).await;

    carry(&from, &to).await.unwrap();
    assert_eq!(rows(&to).await, "[]");
    assert!(pause::current(&to.pool).await.unwrap().is_none());
    // The next pause can be made.
    pause::pause(&to.pool, "alice", "cli", None).await.unwrap();

    from.drop().await;
    to.drop().await;
}

/// The failed database has the newer migrations; the restored one may lack a column of it.
#[tokio::test]
async fn sys170_carry_over_copies_the_columns_the_target_has() {
    let (from, to) = (TestDb::migrated().await, TestDb::migrated().await);
    two_pauses(&from).await;
    from.exec("alter table pauses add column newer text not null default 'x'")
        .await
        .unwrap();
    let want = rows(&from).await;

    carry(&from, &to).await.unwrap();
    assert_eq!(rows(&to).await, want);

    from.drop().await;
    to.drop().await;
}

#[tokio::test]
async fn sys170_carry_over_skips_a_table_missing_on_either_side() {
    let (with, without) = (TestDb::migrated().await, TestDb::empty().await);
    two_pauses(&with).await;
    let before = rows(&with).await;

    // No table to read: the target keeps what it has.
    carry(&without, &with).await.unwrap();
    assert_eq!(rows(&with).await, before);

    // No table to write: none is made.
    carry(&with, &without).await.unwrap();
    let made: bool = sqlx::query_scalar("select to_regclass('pauses') is not null")
        .fetch_one(&without.pool)
        .await
        .unwrap();
    assert!(!made);

    with.drop().await;
    without.drop().await;
}

#[tokio::test]
async fn sys170_carry_over_reports_a_copy_that_fails() {
    let (from, to) = (TestDb::migrated().await, TestDb::migrated().await);
    pause::pause(&from.pool, "alice", "cli", Some("refused"))
        .await
        .unwrap();
    to.exec("alter table pauses add constraint refuses check (note is distinct from 'refused')")
        .await
        .unwrap();

    assert!(carry(&from, &to).await.is_err());

    from.drop().await;
    to.drop().await;
}
