//! Who answered an item (F179, SYS-95): the author on the row, the words for it,
//! and the fingerprint of a judged diff.

use b42_inbox::cli::{self, InboxCommand};
use b42_inbox::store::{self, AnswerError, NewItem, answer, answer_as_bureau42};
use b42_inbox::{Author, Notifier, author_words, diff_fingerprint};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _title: &str, _body: &str) {}
}

async fn setup() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("inbox_author").await;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    (schema, pool)
}

async fn add(pool: &PgPool) -> i64 {
    store::add(
        pool,
        &NewItem {
            kind: "exception".into(),
            subject: "s".into(),
            title: "t".into(),
            body: String::new(),
            options: vec!["approve".into(), "send back".into()],
        },
    )
    .await
    .unwrap()
}

/// (answer, note, answered_by, has a time)
async fn row(pool: &PgPool, id: i64) -> (Option<String>, Option<String>, String, bool) {
    sqlx::query_as(
        "select answer, note, answered_by, answered_at is not null from inbox_items where id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[test]
fn sys95_bureau42_is_worded_as_unconfirmed_and_a_kept_decision_as_the_owners() {
    assert_eq!(
        author_words(Author::Bureau42 {
            decision: 7,
            kept: false
        }),
        "bureau42 in auto mode, unconfirmed (ASSUMPTION), decision 7"
    );
    assert_eq!(author_words(Author::Owner), "the owner");
    assert_eq!(
        author_words(Author::Bureau42 {
            decision: 7,
            kept: true
        }),
        "the owner"
    );
}

#[tokio::test]
async fn sys95_sys10_an_answer_carries_its_author_and_the_first_one_wins() {
    let (_schema, pool) = setup().await;
    let mut conn = pool.acquire().await.unwrap();

    let a = add(&pool).await;
    answer_as_bureau42(&mut conn, a, "send back", Some("  keep the job "))
        .await
        .unwrap();
    let want = (
        Some("send back".to_owned()),
        Some("keep the job".to_owned()),
        "bureau42".to_owned(),
        true,
    );
    assert_eq!(row(&pool, a).await, want);
    assert_eq!(
        answer(&pool, a, "approve", None).await,
        Err(AnswerError::AlreadyAnswered)
    );
    assert_eq!(row(&pool, a).await, want);

    let b = add(&pool).await;
    answer(&pool, b, "approve", None).await.unwrap();
    assert_eq!(
        answer_as_bureau42(&mut conn, b, "send back", Some("no")).await,
        Err(AnswerError::AlreadyAnswered)
    );
    assert_eq!(
        row(&pool, b).await,
        (Some("approve".into()), None, "owner".into(), true)
    );
    drop(conn);
    pool.close().await;
}

#[tokio::test]
async fn sys95_bureau42_answers_under_the_same_rules_as_the_owner() {
    let (_schema, pool) = setup().await;
    let mut conn = pool.acquire().await.unwrap();
    let id = add(&pool).await;
    assert_eq!(
        answer_as_bureau42(&mut conn, id, "send back", Some("  ")).await,
        Err(AnswerError::NoteRequired)
    );
    assert_eq!(
        answer_as_bureau42(&mut conn, id, "allow", None).await,
        Err(AnswerError::InvalidOption)
    );
    assert_eq!(
        answer_as_bureau42(&mut conn, id + 100, "approve", None).await,
        Err(AnswerError::UnknownId)
    );
    assert_eq!(row(&pool, id).await.0, None);

    // Inside the caller's transaction: rolled back, nothing is answered.
    let mut tx = pool.begin().await.unwrap();
    answer_as_bureau42(&mut tx, id, "approve", None)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(row(&pool, id).await.0, None);
    drop(conn);
    pool.close().await;
}

#[tokio::test]
async fn sys95_an_item_view_says_who_answered() {
    let (_schema, pool) = setup().await;
    let mut conn = pool.acquire().await.unwrap();
    let a = add(&pool).await;
    let b = add(&pool).await;
    answer_as_bureau42(&mut conn, a, "approve", None)
        .await
        .unwrap();
    answer(&pool, b, "approve", None).await.unwrap();

    let mut out = Vec::new();
    let cmd = InboxCommand::List {
        all: true,
        json: false,
    };
    assert_eq!(cli::execute(cmd, &pool, &Quiet, &mut out).await.unwrap(), 0);
    let text = String::from_utf8(out).unwrap();
    let line = |id: i64| {
        text.lines()
            .find(|l| l.starts_with(&format!("#{id} ")))
            .unwrap_or_else(|| panic!("no line for #{id}: {text}"))
    };
    assert!(line(a).contains("bureau42 in auto mode"), "{}", line(a));
    assert!(!line(a).contains("the owner"), "{}", line(a));
    assert!(line(b).contains("the owner"), "{}", line(b));
    assert!(!line(b).contains("bureau42"), "{}", line(b));
    drop(conn);
    pool.close().await;
}

#[test]
fn sys95_the_fingerprint_covers_every_file_of_the_diff() {
    let judged = diff_fingerprint(&[(".github/ci.yml", Some("b1")), ("src/a.rs", Some("a1"))]);
    assert_eq!(
        diff_fingerprint(&[("src/a.rs", Some("a1")), (".github/ci.yml", Some("b1"))]),
        judged,
        "the order of the list says nothing"
    );
    for other in [
        vec![(".github/ci.yml", Some("b1")), ("src/a.rs", Some("a2"))],
        vec![(".github/ci.yml", Some("b1")), ("src/a.rs", None)],
        vec![(".github/ci.yml", Some("b1")), ("src/b.rs", Some("a1"))],
        vec![(".github/ci.yml", Some("b1"))],
        vec![
            (".github/ci.yml", Some("b1")),
            ("src/a.rs", Some("a1")),
            ("src/b.rs", Some("c1")),
        ],
    ] {
        assert_ne!(diff_fingerprint(&other), judged, "{other:?}");
    }
}
