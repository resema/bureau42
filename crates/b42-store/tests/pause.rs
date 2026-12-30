//! The pause record (arc42 05 "Pause and resume", SYS-170, SYS-172).

mod common;
use common::TestDb;

use b42_store::{heartbeat, hold, pause};
use std::time::Duration;

/// A row of `pauses`, without its times.
#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Row {
    paused_by: String,
    paused_via: String,
    note: Option<String>,
    ended: bool,
    resumed_by: Option<String>,
    resumed_via: Option<String>,
}

async fn rows(db: &TestDb) -> Vec<Row> {
    sqlx::query_as(
        "select paused_by, paused_via, note, resumed_at is not null as ended, \
         resumed_by, resumed_via from pauses order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap()
}

fn open(by: &str, via: &str, note: Option<&str>) -> Row {
    Row {
        paused_by: by.into(),
        paused_via: via.into(),
        note: note.map(Into::into),
        ended: false,
        resumed_by: None,
        resumed_via: None,
    }
}

/// The database's time now, as text that casts back to the same instant.
async fn now(db: &TestDb) -> String {
    sqlx::query_scalar("select clock_timestamp()::text")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

/// Whether `column` of the only row lies between `before` and now.
async fn since_then(db: &TestDb, column: &str, before: &str) -> bool {
    sqlx::query_scalar(&format!(
        "select {column} between $1::timestamptz and clock_timestamp() from pauses"
    ))
    .bind(before)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys170_a_pause_keeps_who_when_from_where_and_why() {
    let db = TestDb::migrated().await;
    assert!(pause::current(&db.pool).await.unwrap().is_none());
    let before = now(&db).await;

    pause::pause(&db.pool, "alice", "cli", Some("weekly window at 98 %"))
        .await
        .unwrap();

    assert_eq!(
        rows(&db).await,
        [open("alice", "cli", Some("weekly window at 98 %"))]
    );
    assert!(since_then(&db, "paused_at", &before).await);
    let p = pause::current(&db.pool).await.unwrap().expect("paused");
    assert_eq!(p.by, "alice");
    assert_eq!(p.via, "cli");
    assert_eq!(p.note.as_deref(), Some("weekly window at 98 %"));
    db.drop().await;
}

#[tokio::test]
async fn sys170_a_second_pause_keeps_who_and_since_and_replaces_only_a_given_note() {
    let db = TestDb::migrated().await;
    pause::pause(&db.pool, "alice", "cli", Some("first"))
        .await
        .unwrap();
    db.exec("update pauses set paused_at = '2026-01-02 03:04:05+00'")
        .await
        .unwrap();
    let since = pause::current(&db.pool).await.unwrap().unwrap().since;
    let kept = || async {
        sqlx::query_scalar::<_, bool>(
            "select paused_at = '2026-01-02 03:04:05+00'::timestamptz from pauses",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap()
    };

    // No note, or one that is empty once trimmed: the old note stays.
    for none in [None, Some(""), Some("  \n ")] {
        pause::pause(&db.pool, "bob", "board", none).await.unwrap();
        assert_eq!(
            rows(&db).await,
            [open("alice", "cli", Some("first"))],
            "{none:?}"
        );
        assert!(kept().await, "{none:?}");
    }

    pause::pause(&db.pool, "bob", "board", Some("second"))
        .await
        .unwrap();
    assert_eq!(rows(&db).await, [open("alice", "cli", Some("second"))]);
    assert!(kept().await);
    let p = pause::current(&db.pool).await.unwrap().unwrap();
    assert_eq!((p.by.as_str(), p.since), ("alice", since));
    assert_eq!(p.note.as_deref(), Some("second"));
    db.drop().await;
}

#[tokio::test]
async fn sys170_the_note_is_trimmed_and_loses_control_characters() {
    let db = TestDb::migrated().await;
    pause::pause(
        &db.pool,
        "alice",
        "cli",
        Some("  weekly \u{1b}window\u{0} at\u{7} 98 %\r\n  "),
    )
    .await
    .unwrap();
    assert_eq!(
        rows(&db).await,
        [open("alice", "cli", Some("weekly window at 98 %"))]
    );
    // A replacing note is cleaned the same way.
    pause::pause(&db.pool, "alice", "cli", Some("\t line one\nline two \n"))
        .await
        .unwrap();
    assert_eq!(
        rows(&db).await,
        [open("alice", "cli", Some("line oneline two"))]
    );
    db.drop().await;
}

#[tokio::test]
async fn sys170_an_empty_note_is_null() {
    for note in ["", "   ", "\n\t", "\u{1b}\u{7}"] {
        let db = TestDb::migrated().await;
        pause::pause(&db.pool, "alice", "cli", Some(note))
            .await
            .unwrap();
        assert_eq!(rows(&db).await, [open("alice", "cli", None)], "{note:?}");
        db.drop().await;
    }
}

#[tokio::test]
async fn sys172_resume_keeps_the_ended_row_with_who_when_and_from_where() {
    let db = TestDb::migrated().await;
    pause::pause(&db.pool, "alice", "cli", Some("why"))
        .await
        .unwrap();
    let before = now(&db).await;

    let ended = pause::resume(&db.pool, "bob", "board")
        .await
        .unwrap()
        .expect("it was paused");

    assert_eq!(ended.by, "alice");
    assert_eq!(ended.note.as_deref(), Some("why"));
    assert!(pause::current(&db.pool).await.unwrap().is_none());
    let done = Row {
        ended: true,
        resumed_by: Some("bob".into()),
        resumed_via: Some("board".into()),
        ..open("alice", "cli", Some("why"))
    };
    assert_eq!(rows(&db).await, std::slice::from_ref(&done));
    assert!(since_then(&db, "resumed_at", &before).await);

    // The next pause is a new row; the ended one stays as it was.
    pause::pause(&db.pool, "carol", "board", None)
        .await
        .unwrap();
    assert_eq!(rows(&db).await, [done, open("carol", "board", None)]);
    db.drop().await;
}

#[tokio::test]
async fn sys172_resume_while_not_paused_changes_nothing() {
    let db = TestDb::migrated().await;
    assert!(
        pause::resume(&db.pool, "bob", "cli")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(rows(&db).await, []);

    pause::pause(&db.pool, "alice", "cli", None).await.unwrap();
    pause::resume(&db.pool, "bob", "cli").await.unwrap();
    let ended = rows(&db).await;
    assert!(
        pause::resume(&db.pool, "carol", "board")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(rows(&db).await, ended);
    db.drop().await;
}

#[tokio::test]
async fn sys170_the_database_allows_at_most_one_open_pause() {
    let db = TestDb::migrated().await;
    let open = "insert into pauses (paused_at, paused_by, paused_via) values (now(), 'a', 'cli')";
    db.exec(open).await.unwrap();
    assert!(db.exec(open).await.is_err(), "a second open pause");
    // Ended pauses are not limited.
    let end = "update pauses set resumed_at = now(), resumed_by = 'a', resumed_via = 'cli' \
               where resumed_at is null";
    db.exec(end).await.unwrap();
    db.exec(open).await.unwrap();
    db.exec(end).await.unwrap();
    db.exec(open).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn sys170_a_hold_set_or_lifted_leaves_the_pause() {
    let db = TestDb::migrated().await;
    pause::pause(&db.pool, "alice", "cli", Some("why"))
        .await
        .unwrap();
    let paused = [open("alice", "cli", Some("why"))];

    hold::set(&db.pool, "abc").await.unwrap();
    assert_eq!(rows(&db).await, paused);
    hold::lift(&db.pool).await.unwrap();
    assert_eq!(rows(&db).await, paused);
    assert!(pause::current(&db.pool).await.unwrap().is_some());
    db.drop().await;
}

#[tokio::test]
async fn sys172_resume_leaves_a_hold() {
    let db = TestDb::migrated().await;
    hold::set(&db.pool, "abc").await.unwrap();
    pause::pause(&db.pool, "alice", "cli", None).await.unwrap();
    assert!(
        pause::resume(&db.pool, "alice", "cli")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(hold::held(&db.pool).await.unwrap().as_deref(), Some("abc"));
    db.drop().await;
}

#[tokio::test]
async fn sys170_pause_and_resume_wait_for_the_lock_of_new_work() {
    let db = TestDb::migrated().await;

    let mut tx = db.pool.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let pool = db.pool.clone();
    let pausing = tokio::spawn(async move {
        pause::pause(&pool, "alice", "cli", None).await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!pausing.is_finished(), "pause must wait for the lock");
    tx.commit().await.unwrap();
    pausing.await.unwrap();

    let mut tx = db.pool.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let pool = db.pool.clone();
    let resuming = tokio::spawn(async move {
        pause::resume(&pool, "alice", "cli").await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!resuming.is_finished(), "resume must wait for the lock");
    tx.commit().await.unwrap();
    resuming.await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn sys170_the_reason_and_the_text_name_the_time_and_the_note() {
    let db = TestDb::migrated().await;
    pause::pause(&db.pool, "alice", "cli", None).await.unwrap();
    db.exec("update pauses set paused_at = '2026-01-02 03:04:05+00'")
        .await
        .unwrap();
    let want: String = sqlx::query_scalar(
        "select to_char(timestamptz '2026-01-02 03:04:05+00' at time zone \
         coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
         'YYYY-MM-DD HH24:MI')",
    )
    .bind(heartbeat::local_zone())
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let p = pause::current(&db.pool).await.unwrap().unwrap();
    assert_eq!(p.since, want);
    assert_eq!(p.reason(), "no note");
    assert_eq!(
        p.text(),
        format!("bureau42 is paused since {want}: no note")
    );

    pause::pause(&db.pool, "alice", "cli", Some("weekly window at 98 %"))
        .await
        .unwrap();
    let p = pause::current(&db.pool).await.unwrap().unwrap();
    assert_eq!(p.reason(), "weekly window at 98 %");
    assert_eq!(
        p.text(),
        format!("bureau42 is paused since {want}: weekly window at 98 %")
    );
    db.drop().await;
}

/// The host's time zone is read from the environment, so the check runs in a child process
/// of this test binary with `TZ` set.
#[tokio::test]
async fn sys170_the_shown_time_is_in_the_hosts_time_zone() {
    const CHILD: &str = "B42_TEST_PAUSE_ZONE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "sys170_the_shown_time_is_in_the_hosts_time_zone",
                "--exact",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("TZ", "Asia/Tokyo")
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        return;
    }
    let db = TestDb::migrated().await;
    pause::pause(&db.pool, "alice", "cli", None).await.unwrap();
    // Tokyo is nine hours ahead of UTC, all year.
    db.exec("update pauses set paused_at = '2026-01-02 23:04:05+00'")
        .await
        .unwrap();
    let p = pause::current(&db.pool).await.unwrap().unwrap();
    assert_eq!(p.since, "2026-01-03 08:04");
    db.drop().await;
}
