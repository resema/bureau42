//! The pause above the items of `inbox list`, `batch` and the pane of
//! `inbox tui` (#234, arc42 08 "How it is shown").

use b42_inbox::Notifier;
use b42_inbox::cli::{self, InboxCommand};
use b42_inbox::store::{self, NewItem};
use b42_store::pause;
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};

const NOTE: &str = "weekly window at 98 %";

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _title: &str, _body: &str) {}
}

async fn setup() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("inbox_pause").await;
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    (schema, pool)
}

/// Two items of one subject, listed in this order.
async fn add_two(pool: &PgPool) {
    for (kind, title) in [("intent", "Sooner"), ("question", "Later")] {
        store::add(
            pool,
            &NewItem {
                kind: kind.into(),
                subject: "F-7".into(),
                title: title.into(),
                body: String::new(),
                options: vec!["x".into(), "y".into()],
            },
        )
        .await
        .unwrap();
    }
}

/// Pause with a past start; gives `paused since <time>: <reason>`.
async fn pause_now(pool: &PgPool, note: Option<&str>) -> String {
    pause::pause(pool, "owner", "cli", note).await.unwrap();
    sqlx::query("update pauses set paused_at = '2026-01-02 12:34:00+00' where resumed_at is null")
        .execute(pool)
        .await
        .unwrap();
    let p = pause::current(pool).await.unwrap().unwrap();
    format!("paused since {}: {}", p.since, p.reason())
}

async fn resume(pool: &PgPool) {
    pause::resume(pool, "owner", "cli").await.unwrap().unwrap();
}

async fn run(pool: &PgPool, cmd: InboxCommand) -> String {
    let mut out = Vec::new();
    let code = cli::execute(cmd, pool, &Quiet, &mut out).await.unwrap();
    assert_eq!(code, 0);
    String::from_utf8(out).unwrap()
}

async fn list(pool: &PgPool) -> String {
    run(
        pool,
        InboxCommand::List {
            all: false,
            json: false,
        },
    )
    .await
}

async fn list_json(pool: &PgPool, all: bool) -> String {
    run(pool, InboxCommand::List { all, json: true }).await
}

async fn batch(pool: &PgPool) -> String {
    run(pool, InboxCommand::Batch).await
}

async fn pane(pool: &PgPool) -> String {
    run(
        pool,
        InboxCommand::Tui {
            render_once: true,
            width: 80,
            height: 24,
        },
    )
    .await
}

/// The row of the only line with `what`.
fn row_of(text: &str, what: &str) -> usize {
    let rows: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains(what))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(rows.len(), 1, "one line with {what:?} in:\n{text}");
    rows[0]
}

fn filled_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| !l.is_empty()).collect()
}

#[tokio::test]
async fn sys175_list_shows_the_pause_above_the_items_only_while_paused() {
    let (_schema, pool) = setup().await;
    add_two(&pool).await;
    let before = list(&pool).await;
    assert_eq!(before.lines().count(), 2);
    assert!(!before.contains("paused"), "{before}");

    let said = pause_now(&pool, Some(NOTE)).await;
    let paused = list(&pool).await;
    let (first, rest) = paused.split_once('\n').unwrap();
    assert!(first.contains(&said), "{paused}");
    assert_eq!(rest, before);

    resume(&pool).await;
    assert_eq!(list(&pool).await, before);
}

#[tokio::test]
async fn sys175_list_shows_the_pause_with_no_item_and_no_note() {
    let (_schema, pool) = setup().await;
    assert_eq!(list(&pool).await, "");

    let said = pause_now(&pool, None).await;
    assert!(said.ends_with(": no note"), "{said}");
    let paused = list(&pool).await;
    assert_eq!(paused.lines().count(), 1, "{paused}");
    assert!(paused.contains(&said), "{paused}");

    resume(&pool).await;
    assert_eq!(list(&pool).await, "");
}

#[tokio::test]
async fn sys175_batch_shows_the_pause_above_the_items_and_does_not_count_it() {
    let (_schema, pool) = setup().await;
    add_two(&pool).await;
    let before = batch(&pool).await;
    assert!(before.starts_with("# Inbox: 2 open\n"), "{before}");
    assert!(!before.contains("paused"), "{before}");

    let said = pause_now(&pool, Some(NOTE)).await;
    let paused = batch(&pool).await;
    assert!(
        row_of(&paused, &said) < row_of(&paused, "## F-7"),
        "{paused}"
    );
    let rest: Vec<&str> = filled_lines(&paused)
        .into_iter()
        .filter(|l| !l.contains(&said))
        .collect();
    assert_eq!(rest, filled_lines(&before), "{paused}");

    resume(&pool).await;
    assert_eq!(batch(&pool).await, before);
}

#[tokio::test]
async fn sys175_batch_shows_the_pause_with_no_item() {
    let (_schema, pool) = setup().await;
    assert_eq!(batch(&pool).await, "# Inbox: 0 open\n");

    let said = pause_now(&pool, Some(NOTE)).await;
    let paused = batch(&pool).await;
    row_of(&paused, &said);
    row_of(&paused, "# Inbox: 0 open");
    assert_eq!(filled_lines(&paused).len(), 2, "{paused}");

    resume(&pool).await;
    assert_eq!(batch(&pool).await, "# Inbox: 0 open\n");
}

#[tokio::test]
async fn sys175_tui_pane_shows_the_pause_above_the_items_only_while_paused() {
    let (_schema, pool) = setup().await;
    add_two(&pool).await;
    let before = pane(&pool).await;
    assert!(!before.contains("paused"), "{before}");

    let said = pause_now(&pool, Some(NOTE)).await;
    let paused = pane(&pool).await;
    let line = row_of(&paused, &said);
    let first = row_of(&paused, "Sooner");
    assert!(line < first, "{paused}");
    assert_eq!(row_of(&paused, "Later"), first + 1, "{paused}");
    assert!(paused.lines().nth(first).unwrap().starts_with("> #"));
    row_of(&paused, "Inbox — 2 open");
    assert_eq!(row_of(&paused, "j/k move · enter answer · q quit"), 23);
    assert_eq!(paused.lines().count(), 24);

    resume(&pool).await;
    assert_eq!(pane(&pool).await, before);
}

#[tokio::test]
async fn sys175_tui_pane_shows_the_pause_with_no_item() {
    let (_schema, pool) = setup().await;
    let before = pane(&pool).await;
    assert!(!before.contains("paused"), "{before}");

    let said = pause_now(&pool, Some(NOTE)).await;
    let paused = pane(&pool).await;
    let line = row_of(&paused, &said);
    assert!(line < row_of(&paused, "Nothing needs you."), "{paused}");
    row_of(&paused, "Inbox — 0 open");
    assert_eq!(paused.lines().count(), 24);

    resume(&pool).await;
    assert_eq!(pane(&pool).await, before);
}

#[tokio::test]
async fn sys175_tui_pane_cuts_a_long_note_to_its_width() {
    let (_schema, pool) = setup().await;
    add_two(&pool).await;
    let note = format!("{} tail-of-the-note", "long ".repeat(30).trim_end());
    pause_now(&pool, Some(&note)).await;

    let paused = pane(&pool).await;
    let line = row_of(&paused, "paused since");
    assert!(line < row_of(&paused, "Sooner"), "{paused}");
    // One row of the note, the rest is cut and not wrapped.
    assert_eq!(row_of(&paused, "long long"), line, "{paused}");
    assert!(!paused.contains("tail-of-the-note"), "{paused}");
}

#[tokio::test]
async fn sys175_list_json_is_the_same_while_paused_as_the_text_list_is_not() {
    let (_schema, pool) = setup().await;
    let empty = list_json(&pool, false).await;
    add_two(&pool).await;
    let open = list_json(&pool, false).await;
    let all = list_json(&pool, true).await;

    let said = pause_now(&pool, Some(NOTE)).await;
    assert!(list(&pool).await.contains(&said));
    assert_eq!(list_json(&pool, false).await, open);
    assert_eq!(list_json(&pool, true).await, all);

    sqlx::query("delete from inbox_items")
        .execute(&pool)
        .await
        .unwrap();
    assert!(list(&pool).await.contains(&said));
    assert_eq!(list_json(&pool, false).await, empty);
}
