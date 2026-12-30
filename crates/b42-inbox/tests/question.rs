//! `answer` on a `question` item needs a note: the note is the answer (arc42 08).

use b42_inbox::store::{self, AnswerError, NewItem};
use b42_inbox::{Notifier, cli};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _title: &str, _body: &str) {}
}

async fn database() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("question").await;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    (schema, pool)
}

/// As the daemon inserts it: without the two option check of `b42 inbox add`.
async fn question_item(pool: &PgPool, options: &[&str]) -> i64 {
    let item = NewItem {
        kind: "question".into(),
        subject: "bug #12".into(),
        title: "Keep or drop the rows?".into(),
        body: "Keep or drop the rows?".into(),
        options: options.iter().map(|o| o.to_string()).collect(),
    };
    store::add(pool, &item).await.unwrap()
}

async fn stored(pool: &PgPool, id: i64) -> (Option<String>, Option<String>) {
    sqlx::query_as("select answer, note from inbox_items where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn answer_on_a_question_item_is_refused_without_a_note_and_taken_with_one() {
    let (_schema, pool) = database().await;
    let id = question_item(&pool, &["answer"]).await;

    for note in [None, Some(""), Some("  \n ")] {
        assert_eq!(
            store::answer(&pool, id, "answer", note).await,
            Err(AnswerError::NoteRequired),
            "{note:?}"
        );
        assert_eq!(stored(&pool, id).await, (None, None));
    }

    store::answer(&pool, id, "answer", Some("Keep them."))
        .await
        .unwrap();
    assert_eq!(
        stored(&pool, id).await,
        (Some("answer".into()), Some("Keep them.".into()))
    );

    // A question item with other options answers as before.
    let other = question_item(&pool, &["yes", "no"]).await;
    store::answer(&pool, other, "yes", None).await.unwrap();
    assert_eq!(stored(&pool, other).await, (Some("yes".into()), None));
    pool.close().await;
}

#[tokio::test]
async fn b42_inbox_answer_refuses_a_question_without_a_note_with_exit_2() {
    let (_schema, pool) = database().await;
    let id = question_item(&pool, &["answer"]).await;
    let answer = |note: Option<&str>| cli::InboxCommand::Answer {
        id,
        option: "answer".into(),
        note: note.map(str::to_owned),
    };
    let mut out = Vec::new();

    let code = cli::execute(answer(None), &pool, &Silent, &mut out)
        .await
        .unwrap();
    assert_eq!(code, cli::EXIT_INVALID);
    assert_eq!(stored(&pool, id).await, (None, None));

    let code = cli::execute(answer(Some("Keep them.")), &pool, &Silent, &mut out)
        .await
        .unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        stored(&pool, id).await,
        (Some("answer".into()), Some("Keep them.".into()))
    );
    pool.close().await;
}
