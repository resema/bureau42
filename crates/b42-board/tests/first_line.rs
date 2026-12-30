//! The board names the chosen bug and what it waits for (F188, story
//! `board-line`, SYS-113, SYS-115; arc42 05 "Board").

mod common;

use b42_board::db::load_board;
use b42_board::model::App;
use b42_board::render::frame_text;
use b42_store::first;
use b42_store::usage::{self, RawLimit, Reading};
use common::TestDb;

const WIDTH: u16 = 80;
const HEIGHT: u16 = 20;

/// A migrated schema with the repository `demo` and its recorded bugs #1 and #2.
async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, n, 'bug ' || n, 'recorded' from repos, generate_series(1, 2) n",
    )
    .await
    .unwrap();
    db
}

/// Record a current reading of `pct` percent of the plan window.
async fn reading(db: &TestDb, pct: f64) {
    let now: i64 = sqlx::query_scalar("select extract(epoch from now())::bigint")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let r = Reading {
        at: now,
        five_hour: Some(RawLimit {
            pct,
            resets_at: now + 3600,
        }),
        seven_day: None,
    };
    usage::record_reading(&db.pool, None, &r).await.unwrap();
}

async fn choose(db: &TestDb) {
    first::choose(&db.pool, 2, None).await.unwrap();
}

/// The board as `b42 board` loads and draws it, in a pane `width` wide.
async fn screen(db: &TestDb, width: u16) -> String {
    let app = App::new(load_board(&db.pool).await.unwrap());
    frame_text(&app, width, HEIGHT)
}

/// The one line that names the chosen bug; it is below the tabs and above the
/// heading of the view.
fn first_line(screen: &str) -> &str {
    let lines: Vec<&str> = screen.lines().collect();
    let found: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_start().starts_with("first:"))
        .collect();
    assert_eq!(found.len(), 1, "one line names the first bug:\n{screen}");
    let heading = lines
        .iter()
        .position(|l| l.contains("needs you ·"))
        .expect("the heading of the view");
    assert!(lines[0].contains("needs you 0"), "the tabs stay:\n{screen}");
    assert!(
        found[0] > 0 && found[0] < heading,
        "the line is under the tabs:\n{screen}"
    );
    lines[found[0]].trim()
}

#[tokio::test]
async fn f188_the_board_line_names_the_plan_window_and_when_it_frees() {
    let db = db().await;
    reading(&db, 90.0).await;
    choose(&db).await;
    let frees_at = usage::plan_window(&db.pool, 2.5)
        .await
        .unwrap()
        .frees_at
        .expect("a reset time");
    let text = screen(&db, WIDTH).await;
    assert_eq!(
        first_line(&text),
        format!("first: demo#2, waits for the plan window (frees {frees_at})"),
        "{text}"
    );
    db.drop().await;
}

#[tokio::test]
async fn f188_the_board_line_names_ci() {
    let db = db().await;
    reading(&db, 10.0).await;
    choose(&db).await;
    db.exec("update bugs set state = 'reproducing' where issue_number = 2")
        .await
        .unwrap();
    let text = screen(&db, WIDTH).await;
    assert_eq!(
        first_line(&text),
        "first: demo#2, waits for CI of the bug's test",
        "{text}"
    );
    db.drop().await;
}

#[tokio::test]
async fn f188_the_board_line_names_the_bug_with_nothing_to_wait_for() {
    let db = db().await;
    reading(&db, 10.0).await;
    choose(&db).await;
    let text = screen(&db, WIDTH).await;
    let line = first_line(&text);
    assert!(line.starts_with("first: demo#2"), "{text}");
    for wait in ["waits for", "plan window", "plan usage", "CI", "deploy"] {
        assert!(!line.contains(wait), "no wait `{wait}`:\n{text}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f188_the_board_has_no_line_once_the_choice_is_deleted() {
    let db = db().await;
    reading(&db, 10.0).await;
    let before = screen(&db, WIDTH).await;
    assert!(!before.contains("first:"), "{before}");
    choose(&db).await;
    let chosen = screen(&db, WIDTH).await;
    assert!(first_line(&chosen).starts_with("first: demo#2"), "{chosen}");
    first::delete(&db.pool).await.unwrap();
    assert_eq!(screen(&db, WIDTH).await, before, "the screen is as before");
    db.drop().await;
}

/// The repository's name and the recorded read error come from the database.
#[tokio::test]
async fn f188_the_board_line_loses_control_characters_of_database_text() {
    let db = db().await;
    choose(&db).await;
    db.exec(r"update repos set name = E'de\x01m\x1bo'")
        .await
        .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    usage::record_read_failure(&mut conn, "no\x07 cl\x1bau\r\nde\t")
        .await
        .unwrap();
    drop(conn);
    let text = screen(&db, WIDTH).await;
    let line = first_line(&text);
    assert!(line.starts_with("first: demo#2"), "{text}");
    assert!(line.ends_with("cannot be read: no claude"), "{text}");
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn f188_the_board_line_is_cut_to_the_pane() {
    let db = db().await;
    choose(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    usage::record_read_failure(&mut conn, &"long ".repeat(40))
        .await
        .unwrap();
    drop(conn);
    for width in [40, 60] {
        let text = screen(&db, width).await;
        let line = first_line(&text);
        assert!(line.starts_with("first: demo#2"), "{width}: {text}");
        assert!(line.ends_with('…'), "{width}: {text}");
        assert!(
            line.chars().count() <= usize::from(width),
            "{width}: {text}"
        );
        // One line only: the rest of the text does not wrap onto another.
        assert_eq!(
            text.lines().filter(|l| l.contains("long")).count(),
            1,
            "{width}: {text}"
        );
    }
    db.drop().await;
}
