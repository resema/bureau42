//! The inbox pane answering through `b42_inbox::store::answer`, on a private schema.

mod common;

use b42_board::db::load_inbox;
use b42_board::inbox::{Answerer, InboxPane};
use b42_board::model::Key;
use b42_board::tui::Pane;
use b42_inbox::store;
use common::TestDb;

async fn seed(db: &TestDb) {
    db.exec(
        "insert into inbox_items (kind, subject, title, body, options) values \
         ('intent', 'demo F21', 'gift wrapping', 'the intent', '{approve,\"send back\",drop}'), \
         ('exception', 'demo#16', 'CI red', 'red', '{retry,drop}'), \
         ('question', 'loose', 'a question', 'why', '{yes,no}')",
    )
    .await
    .unwrap();
}

/// The pane as `b42 inbox` builds it: the answerer is `store::answer`.
async fn pane(db: &TestDb) -> InboxPane {
    let pool = db.pool.clone();
    let answer: Answerer = Box::new(move |id, option, note| {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(store::answer(&pool, id, option, note))
        })
    });
    InboxPane::new(load_inbox(&db.pool).await.unwrap(), answer)
}

async fn answer_of(db: &TestDb, subject: &str) -> (Option<String>, Option<String>) {
    sqlx::query_as("select answer, note from inbox_items where subject = $1")
        .bind(subject)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn u6_a_key_stores_the_answer_and_the_item_leaves_the_pane() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    let mut p = pane(&db).await;
    assert_eq!(p.items.len(), 3);
    p.key(Key::Char('a'));
    assert_eq!(
        answer_of(&db, "demo F21").await,
        (Some("approve".into()), None)
    );
    assert_eq!(p.current().unwrap().reference, "demo#16");
    p.set_data(load_inbox(&db.pool).await.unwrap());
    assert_eq!(p.items.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn u6_send_back_needs_the_note_and_stores_it() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    let mut p = pane(&db).await;
    p.key(Key::Char('s'));
    assert_eq!(answer_of(&db, "demo F21").await, (None, None));
    assert!(p.message.as_deref().unwrap().contains("needs a note"));
    // The note line is open: a leading `n` is text, too.
    for c in "no round per line".chars() {
        p.key(Key::Char(c));
    }
    p.key(Key::Enter);
    p.key(Key::Char('s'));
    assert_eq!(
        answer_of(&db, "demo F21").await,
        (Some("send back".into()), Some("no round per line".into()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn bug158_send_back_without_a_note_opens_the_note_line() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    let mut p = pane(&db).await;
    p.key(Key::Char('s'));
    assert_eq!(answer_of(&db, "demo F21").await, (None, None));
    assert_eq!(p.draft.as_deref(), Some(""), "the note line is open");
}

#[tokio::test(flavor = "multi_thread")]
async fn u6_an_item_answered_elsewhere_says_so_and_a_missing_option_changes_nothing() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    let mut p = pane(&db).await;
    // `b42 inbox answer` wins the race.
    store::answer(&db.pool, 1, "drop", None).await.unwrap();
    p.key(Key::Char('a'));
    assert_eq!(p.message.as_deref(), Some("#1 was already answered"));
    assert_eq!(answer_of(&db, "demo F21").await.0.as_deref(), Some("drop"));
    // The exception has no approve.
    p.set_data(load_inbox(&db.pool).await.unwrap());
    p.key(Key::Char('a'));
    assert_eq!(p.message.as_deref(), Some("#2 has no option on 'a'"));
    assert_eq!(answer_of(&db, "demo#16").await.0, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn u6_the_selection_survives_a_refresh_where_another_item_disappears() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    let mut p = pane(&db).await;
    p.key(Key::Down);
    p.key(Key::Down);
    assert_eq!(p.current().unwrap().reference, "loose");
    store::answer(&db.pool, 1, "approve", None).await.unwrap();
    p.set_data(load_inbox(&db.pool).await.unwrap());
    assert_eq!(p.items.len(), 2);
    assert_eq!(p.current().unwrap().reference, "loose");
}

#[tokio::test(flavor = "multi_thread")]
async fn u6_load_inbox_carries_body_options_and_skips_answered() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    store::answer(&db.pool, 2, "drop", None).await.unwrap();
    let items = load_inbox(&db.pool).await.unwrap();
    assert_eq!(
        items
            .iter()
            .map(|i| i.reference.as_str())
            .collect::<Vec<_>>(),
        ["demo F21", "loose"]
    );
    assert_eq!(items[0].body, "the intent");
    assert_eq!(items[0].options, ["approve", "send back", "drop"]);
}
