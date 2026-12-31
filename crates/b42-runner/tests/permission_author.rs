//! Who answered a run `permission` item (F179, arc42 08 "Who answered"): the
//! deny message the runner hands to the hook names bureau42 as the author.

use b42_agent_claude::ClaudeAgent;
use b42_inbox::store::{self, answer, answer_as_bureau42};
use b42_inbox::{Author, author_words};
use b42_runner::permission::{DIR_REL, PermissionWatch};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::path::Path;

const REQUEST: &str = r#"{"session_id":"s","cwd":"/work","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"ls","description":"read"}}"#;

async fn setup() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("runner_perm_author").await;
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    (schema, pool)
}

/// Raise the item of request `stem` and return its id.
async fn raise(pool: &PgPool, watch: &mut PermissionWatch<'_>, home: &Path, stem: &str) -> i64 {
    let dir = home.join(DIR_REL);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{stem}.request.json")), REQUEST).unwrap();
    watch.poll(pool).await.unwrap();
    let open = store::list(pool, false).await.unwrap();
    assert_eq!(open.len(), 1, "one open item for the request");
    assert_eq!(open[0].kind, "permission");
    open[0].id
}

/// bureau42 denies the item and records it, in one transaction. Returns the decision number.
async fn bureau42_denies(pool: &PgPool, item: i64, note: &str) -> i64 {
    let mut tx = pool.begin().await.unwrap();
    answer_as_bureau42(&mut tx, item, "deny", Some(note))
        .await
        .unwrap();
    let number = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note, \
         why, undo, critical) \
         values (1, $1, 'permission', 't', 'a', 'deny', $2, 'w', 'u', false) returning number",
    )
    .bind(item)
    .bind(note)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    number
}

/// The runner reads the answer and writes the file of request `stem`.
async fn answer_file(
    pool: &PgPool,
    watch: &mut PermissionWatch<'_>,
    home: &Path,
    stem: &str,
) -> String {
    watch.poll(pool).await.unwrap();
    std::fs::read_to_string(home.join(DIR_REL).join(format!("{stem}.answer"))).unwrap()
}

/// The hook takes the first line as the verdict and the other lines as the message.
fn assert_bureau42_deny(file: &str, decision: i64, note: &str) {
    let (verdict, message) = file.split_once('\n').unwrap();
    assert_eq!(verdict, "deny", "{file:?}");
    let words = author_words(Author::Bureau42 {
        decision,
        kept: false,
    });
    let author_at = message
        .find(&words)
        .unwrap_or_else(|| panic!("no {words:?} in {file:?}"));
    let after_author = &message[author_at + words.len()..];
    assert!(
        after_author.contains(note),
        "the note follows the author: {file:?}"
    );
    assert!(!message.contains("the owner"), "{file:?}");
}

#[tokio::test]
async fn f179_a_run_permission_deny_of_bureau42_is_named_as_bureau42s() {
    let (_schema, pool) = setup().await;
    let home = tempfile::tempdir().unwrap();
    let mut watch = PermissionWatch::new(&ClaudeAgent, 1, home.path());

    // Earlier records, so that the decision number differs from the item's id.
    for _ in 0..40 {
        sqlx::query(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, \
             undo, critical) values (1, 0, 'permission', 't', 'a', 'deny', 'w', 'u', false)",
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    let item = raise(&pool, &mut watch, home.path(), "1-1").await;
    let decision = bureau42_denies(&pool, item, "use /work instead").await;
    assert_ne!(decision, item);
    let file = answer_file(&pool, &mut watch, home.path(), "1-1").await;

    assert_bureau42_deny(&file, decision, "use /work instead");
    pool.close().await;
}

#[tokio::test]
async fn f179_the_owners_run_permission_answer_is_written_as_before_beside_bureau42s() {
    let (_schema, pool) = setup().await;
    let home = tempfile::tempdir().unwrap();
    let mut watch = PermissionWatch::new(&ClaudeAgent, 1, home.path());

    for (stem, option, note, want) in [
        (
            "1-1",
            "deny",
            Some("use /work instead"),
            "deny\nuse /work instead\n",
        ),
        ("1-2", "deny", None, "deny\n"),
        ("1-3", "allow", None, "allow\n"),
        ("1-4", "allow", Some("this once"), "allow\nthis once\n"),
    ] {
        let item = raise(&pool, &mut watch, home.path(), stem).await;
        answer(&pool, item, option, note).await.unwrap();
        let file = answer_file(&pool, &mut watch, home.path(), stem).await;
        assert_eq!(file, want);
        // The hook removes its request once it has the answer.
        std::fs::remove_file(
            home.path()
                .join(DIR_REL)
                .join(format!("{stem}.request.json")),
        )
        .unwrap();
    }

    // The same watch of the same run: the author is read with each answer.
    let item = raise(&pool, &mut watch, home.path(), "1-5").await;
    let decision = bureau42_denies(&pool, item, "not while the owner is away").await;
    let file = answer_file(&pool, &mut watch, home.path(), "1-5").await;
    let (verdict, message) = file.split_once('\n').unwrap();
    assert_eq!(verdict, "deny", "{file:?}");
    let words = author_words(Author::Bureau42 {
        decision,
        kept: false,
    });
    let (_, after_author) = message
        .split_once(&words)
        .unwrap_or_else(|| panic!("no {words:?} in {file:?}"));
    assert!(
        after_author.contains("not while the owner is away"),
        "the note follows the author: {file:?}"
    );
    pool.close().await;
}
