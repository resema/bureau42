//! The board and its inbox pane show the pause (#234, story `board-shown`,
//! SYS-175; arc42 08 "How it is shown").

mod common;

use b42_board::db::{load_board, load_inbox, load_pause};
use b42_board::inbox::{Answerer, InboxPane};
use b42_board::inbox_render;
use b42_board::model::App;
use b42_board::render;
use b42_board::tui::Pane;
use b42_store::{first, pause};
use common::TestDb;

const WIDTH: u16 = 80;
const HEIGHT: u16 = 24;
const NOTE: &str = "weekly window at 98 %";

/// A migrated schema with one open inbox item and the bug `demo#2` put first,
/// so that the board has a banner of its own under the tabs.
async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 2, 'bug 2', 'recorded' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into inbox_items (kind, subject, title, body, options) values \
         ('intent', 'demo F21', 'gift wrapping', 'the intent', '{approve,\"send back\",drop}')",
    )
    .await
    .unwrap();
    first::choose(&db.pool, 2, None).await.unwrap();
    db
}

/// Pause as `b42 pause` does, with the pause begun long ago, and give the line
/// that names it.
async fn paused(db: &TestDb, note: Option<&str>) -> String {
    pause::pause(&db.pool, "alice", "cli", note).await.unwrap();
    db.exec("update pauses set paused_at = '2026-01-02 12:04:05+00' where resumed_at is null")
        .await
        .unwrap();
    let p = pause::current(&db.pool).await.unwrap().expect("paused");
    assert!(p.since.starts_with("2026-01-0"), "{}", p.since);
    format!(
        "bureau42 is paused since {}: {}",
        p.since,
        note.unwrap_or("no note")
    )
}

async fn resume(db: &TestDb) {
    pause::resume(&db.pool, "alice", "cli")
        .await
        .unwrap()
        .expect("it was paused");
}

/// The board as `b42 board` loads and draws it.
async fn board(db: &TestDb, width: u16) -> String {
    let app = App::new(load_board(&db.pool).await.unwrap());
    render::frame_text(&app, width, HEIGHT)
}

/// The pane as `b42 inbox` builds it; no test here answers.
async fn inbox(db: &TestDb) -> InboxPane {
    let answer: Answerer = Box::new(|_, _, _| Ok(()));
    let mut p = InboxPane::new(load_inbox(&db.pool).await.unwrap(), answer);
    p.set_pause(load_pause(&db.pool).await.unwrap());
    p
}

/// One refresh of the pane: the items and the pause, read anew.
async fn refresh(p: &mut InboxPane, db: &TestDb) {
    p.set_data(load_inbox(&db.pool).await.unwrap());
    p.set_pause(load_pause(&db.pool).await.unwrap());
}

/// The rows of `screen` that are the pause's line.
fn pause_rows(screen: &str) -> Vec<usize> {
    screen
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("bureau42 is paused"))
        .map(|(n, _)| n)
        .collect()
}

fn row_with(screen: &str, what: &str) -> usize {
    screen
        .lines()
        .position(|l| l.contains(what))
        .unwrap_or_else(|| panic!("no `{what}`:\n{screen}"))
}

/// The line stands directly under the tabs, above the chosen bug's line and the
/// heading; the tabs, their counts and the item stay.
fn assert_board_paused(screen: &str, line: &str) {
    let rows = pause_rows(screen);
    assert_eq!(rows, [1], "one line, under the tabs:\n{screen}");
    assert_eq!(screen.lines().nth(1).unwrap().trim(), line, "{screen}");
    assert_eq!(row_with(screen, "needs you 1"), 0, "{screen}");
    let first = row_with(screen, "first: demo#2");
    let heading = row_with(screen, "needs you · 1");
    assert!(1 < first && first < heading, "{screen}");
    assert!(row_with(screen, "gift wrapping") > heading, "{screen}");
}

#[tokio::test]
async fn sys175_board_while_paused_shows_since_when_and_why_under_the_tabs() {
    let db = db().await;
    let line = paused(&db, Some(NOTE)).await;
    let screen = board(&db, WIDTH).await;
    assert_board_paused(&screen, &line);
    db.drop().await;
}

#[tokio::test]
async fn sys175_board_after_resume_no_longer_says_paused() {
    let db = db().await;
    let before = board(&db, WIDTH).await;
    let line = paused(&db, Some(NOTE)).await;
    assert_board_paused(&board(&db, WIDTH).await, &line);
    resume(&db).await;
    assert_eq!(board(&db, WIDTH).await, before, "the screen is as before");
    db.drop().await;
}

#[tokio::test]
async fn sys175_board_refresh_shows_the_pause_and_drops_it() {
    let db = db().await;
    let mut app = App::new(load_board(&db.pool).await.unwrap());
    let before = render::frame_text(&app, WIDTH, HEIGHT);

    let line = paused(&db, Some(NOTE)).await;
    Pane::set_data(&mut app, load_board(&db.pool).await.unwrap());
    assert_board_paused(&render::frame_text(&app, WIDTH, HEIGHT), &line);

    resume(&db).await;
    Pane::set_data(&mut app, load_board(&db.pool).await.unwrap());
    assert_eq!(render::frame_text(&app, WIDTH, HEIGHT), before);
    db.drop().await;
}

#[tokio::test]
async fn sys175_board_a_pause_without_a_note_says_no_note() {
    let db = db().await;
    let line = paused(&db, None).await;
    assert_board_paused(&board(&db, WIDTH).await, &line);
    db.drop().await;
}

#[tokio::test]
async fn sys175_board_a_long_note_is_cut_to_the_pane() {
    let db = db().await;
    paused(&db, Some(&"long ".repeat(40))).await;
    for width in [40, 60] {
        let screen = board(&db, width).await;
        assert_eq!(pause_rows(&screen), [1], "{width}:\n{screen}");
        let line = screen.lines().nth(1).unwrap();
        assert!(line.ends_with('…'), "{width}:\n{screen}");
        assert!(line.chars().count() <= usize::from(width), "{screen}");
        // One line only: the note does not wrap onto another. The chosen
        // bug's line is left out: it may name the pause as its wait.
        assert_eq!(
            screen
                .lines()
                .filter(|l| !l.starts_with("first:") && l.contains("long"))
                .count(),
            1,
            "{width}:\n{screen}"
        );
    }
    db.drop().await;
}

/// The line stands above the selected item; the item and its keys stay.
fn assert_inbox_paused(screen: &str, line: &str) {
    let rows = pause_rows(screen);
    assert_eq!(rows.len(), 1, "one line names the pause:\n{screen}");
    assert_eq!(
        screen.lines().nth(rows[0]).unwrap().trim(),
        line,
        "{screen}"
    );
    for what in ["T1 intent", "gift wrapping", "the intent", "[a] approve"] {
        assert!(
            rows[0] < row_with(screen, what),
            "above `{what}`:\n{screen}"
        );
    }
    assert_eq!(screen.lines().count(), usize::from(HEIGHT), "{screen}");
}

#[tokio::test]
async fn sys175_inbox_pane_while_paused_shows_the_line_above_its_items() {
    let db = db().await;
    let line = paused(&db, Some(NOTE)).await;
    let p = inbox(&db).await;
    assert_inbox_paused(&inbox_render::frame_text(&p, WIDTH, HEIGHT), &line);
    db.drop().await;
}

#[tokio::test]
async fn sys175_inbox_pane_the_pause_is_no_item_and_not_in_need_you() {
    let db = db().await;
    let items = load_inbox(&db.pool).await.unwrap().len();
    let line = paused(&db, Some(NOTE)).await;

    let p = inbox(&db).await;
    assert_eq!(p.items.len(), items);
    assert_eq!(p.current().unwrap().reference, "demo F21");

    let v = load_board(&db.pool).await.unwrap();
    assert_eq!(v.needs_you.len(), items);
    assert_board_paused(&board(&db, WIDTH).await, &line);
    db.drop().await;
}

#[tokio::test]
async fn sys175_inbox_pane_with_no_item_still_shows_the_line() {
    let db = db().await;
    db.exec("delete from inbox_items").await.unwrap();
    let line = paused(&db, None).await;
    let p = inbox(&db).await;
    assert!(p.items.is_empty() && p.current().is_none());
    let screen = inbox_render::frame_text(&p, WIDTH, HEIGHT);
    let rows = pause_rows(&screen);
    assert_eq!(rows.len(), 1, "{screen}");
    assert_eq!(screen.lines().nth(rows[0]).unwrap().trim(), line);
    assert!(rows[0] < row_with(&screen, "nothing needs you"), "{screen}");
    db.drop().await;
}

#[tokio::test]
async fn sys175_inbox_pane_refresh_shows_the_pause_and_after_resume_drops_it() {
    let db = db().await;
    let mut p = inbox(&db).await;
    let before = inbox_render::frame_text(&p, WIDTH, HEIGHT);
    assert!(!before.contains("paused"), "{before}");

    let line = paused(&db, Some(NOTE)).await;
    refresh(&mut p, &db).await;
    assert_inbox_paused(&inbox_render::frame_text(&p, WIDTH, HEIGHT), &line);

    resume(&db).await;
    refresh(&mut p, &db).await;
    assert_eq!(
        inbox_render::frame_text(&p, WIDTH, HEIGHT),
        before,
        "the screen is as before"
    );
    db.drop().await;
}

#[tokio::test]
async fn sys175_inbox_pane_a_long_note_is_cut_to_the_pane() {
    let db = db().await;
    paused(&db, Some(&"long ".repeat(40))).await;
    let p = inbox(&db).await;
    for width in [40, 60] {
        let screen = inbox_render::frame_text(&p, width, HEIGHT);
        let rows = pause_rows(&screen);
        assert_eq!(rows.len(), 1, "{width}:\n{screen}");
        let line = screen.lines().nth(rows[0]).unwrap();
        assert!(line.ends_with('…'), "{width}:\n{screen}");
        assert!(line.chars().count() <= usize::from(width), "{screen}");
        assert_eq!(
            screen.lines().filter(|l| l.contains("long")).count(),
            1,
            "{width}:\n{screen}"
        );
    }
    db.drop().await;
}
