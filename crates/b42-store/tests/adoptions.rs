//! F209 s1: the stored adoptions, the mark of a taken text and the "left alone" item.

mod common;
use b42_store::adoptions::{self, Adoption};
use common::TestDb;
use sqlx::PgConnection;

/// A migrated schema with one repository, and its id.
async fn with_repo() -> (TestDb, i64) {
    let db = TestDb::migrated().await;
    let id = repo(&db, "r").await;
    (db, id)
}

async fn repo(db: &TestDb, name: &str) -> i64 {
    sqlx::query_scalar("insert into repos (name, github) values ($1, 'o/' || $1) returning id")
        .bind(name)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

fn adoption(title: &str, body: &str, changed_at: &str) -> Adoption {
    Adoption {
        title: title.into(),
        body: body.into(),
        changed_at: changed_at.into(),
    }
}

async fn save(db: &TestDb, repo: i64, issue: i32, adoption: &Adoption) {
    let mut conn = db.pool.acquire().await.unwrap();
    adoptions::save(&mut conn, repo, issue, adoption)
        .await
        .unwrap();
}

async fn read(db: &TestDb, repo: i64, issue: i32) -> Option<Adoption> {
    let mut conn = db.pool.acquire().await.unwrap();
    adoptions::read(&mut conn, repo, issue).await.unwrap()
}

#[tokio::test]
async fn f209_an_adoption_is_read_back_as_it_was_taken() {
    let (db, id) = with_repo().await;
    let other = repo(&db, "s").await;
    assert_eq!(read(&db, id, 7).await, None);
    let taken = adoption(
        "a 'title'",
        "line\r\n<!-- hidden -->\n\u{1b}[31m\u{202e}end\n",
        "2026-12-03T10:00:05Z",
    );
    save(&db, id, 7, &taken).await;
    assert_eq!(read(&db, id, 7).await, Some(taken));
    assert_eq!(read(&db, id, 8).await, None, "one issue only");
    assert_eq!(read(&db, other, 7).await, None, "one repository only");
    let in_time: bool = sqlx::query_scalar(
        "select adopted_at between now() - interval '1 minute' and now() \
         and changed_at = '2026-12-03 10:00:05+00'::timestamptz \
         from adoptions where repo_id = $1 and issue_number = 7",
    )
    .bind(id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(in_time, "adopted_at is the database's time");
    db.drop().await;
}

#[tokio::test]
async fn f209_adopting_again_replaces_the_row() {
    let (db, id) = with_repo().await;
    let first = adoption("old", "old body", "2026-12-03T10:00:00Z");
    let second = adoption("new", "new body", "2026-12-04T10:00:00Z");
    let neighbour = adoption("n", "n", "2026-12-01T10:00:00Z");
    save(&db, id, 7, &first).await;
    save(&db, id, 8, &neighbour).await;
    db.exec("update adoptions set adopted_at = '2026-01-01 00:00+00'")
        .await
        .unwrap();
    save(&db, id, 7, &second).await;
    assert_eq!(read(&db, id, 7).await, Some(second));
    assert_eq!(read(&db, id, 8).await, Some(neighbour));
    let rows: Vec<(i32, bool)> = sqlx::query_as(
        "select issue_number, adopted_at > '2026-06-01'::timestamptz \
         from adoptions order by issue_number",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(rows, [(7, true), (8, false)]);
    db.drop().await;
}

#[tokio::test]
async fn f209_an_adoption_is_written_and_read_in_the_callers_transaction() {
    let (db, id) = with_repo().await;
    let taken = adoption("t", "b", "2026-12-03T10:00:00Z");
    let mut tx = db.pool.begin().await.unwrap();
    adoptions::save(&mut tx, id, 7, &taken).await.unwrap();
    assert_eq!(
        adoptions::read(&mut tx, id, 7).await.unwrap(),
        Some(taken.clone())
    );
    assert_eq!(read(&db, id, 7).await, None, "not committed yet");
    tx.rollback().await.unwrap();
    assert_eq!(read(&db, id, 7).await, None, "rolled back");
    db.drop().await;
}

/// A schema as it is before the adoptions' migration, with one repository.
async fn before_adoptions() -> TestDb {
    let db = TestDb::empty().await;
    let version = b42_store::MIGRATOR
        .iter()
        .find(|m| m.description.contains("adoptions"))
        .expect("a migration named *_adoptions.sql")
        .version;
    let before: Vec<_> = b42_store::MIGRATOR
        .iter()
        .filter(|m| m.version < version)
        .cloned()
        .collect();
    let old = sqlx::migrate::Migrator {
        migrations: before.into(),
        ..sqlx::migrate!("./migrations")
    };
    old.run(&db.pool).await.unwrap();
    repo(&db, "r").await;
    db
}

async fn bug(db: &TestDb, number: i32, state: &str) {
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, $1, 't', $2 from repos",
    )
    .bind(number)
    .bind(state)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn f209_the_migration_marks_the_text_of_bugs_with_a_run_or_past_recorded() {
    let db = before_adoptions().await;
    bug(&db, 1, "recorded").await;
    // Recorded again after a run: the text was taken.
    for (number, status) in [(2, "failed"), (3, "running"), (4, "succeeded")] {
        bug(&db, number, "recorded").await;
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status) \
             select id, 'reproduce', 'h', $2 from bugs where issue_number = $1",
        )
        .bind(number)
        .bind(status)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let past = [
        "reproducing",
        "red",
        "fixing",
        "green",
        "queued",
        "done",
        "exception",
    ];
    for (number, state) in (5..).zip(past) {
        bug(&db, number, state).await;
    }

    b42_store::migrate(&db.pool).await.unwrap();
    // A bug recorded afterwards has no mark.
    bug(&db, 12, "recorded").await;

    let marked: Vec<(i32, bool)> = sqlx::query_as(
        "select issue_number, text_taken_at is not null from bugs order by issue_number",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let want: Vec<(i32, bool)> = (1..=12).map(|n| (n, n != 1 && n != 12)).collect();
    assert_eq!(marked, want);
    db.drop().await;
}

const TITLE: &str = "Issue #7 is left alone: not the owner's";
const BODY: &str = "Take it on with `b42 adopt 7`.";

/// What a test reads of an Inbox item.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
struct Row {
    id: i64,
    kind: String,
    subject: String,
    title: String,
    body: String,
    options: Vec<String>,
    answer: Option<String>,
    answered_by: String,
    answered: bool,
    repo_id: Option<i64>,
}

async fn items(db: &TestDb) -> Vec<Row> {
    sqlx::query_as(
        "select id, kind, subject, title, body, options, answer, answered_by, \
         answered_at is not null as answered, repo_id from inbox_items order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap()
}

async fn open_items(db: &TestDb) -> Vec<Row> {
    let mut all = items(db).await;
    all.retain(|i| i.answer.is_none());
    all
}

async fn conn(db: &TestDb) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
    db.pool.acquire().await.unwrap()
}

async fn raise(conn: &mut PgConnection, repo: i64, issue: i32) -> Option<i64> {
    let title = format!("Issue #{issue} is left alone: not the owner's");
    adoptions::raise_left_alone(conn, repo, issue, &title, BODY)
        .await
        .unwrap()
}

async fn close(db: &TestDb, repo: i64, issue: i32, by: &str) {
    adoptions::close_left_alone(&mut *conn(db).await, repo, issue, by)
        .await
        .unwrap();
}

async fn forget(db: &TestDb, repo: i64, issue: i32) {
    adoptions::forget_left_alone(&mut *conn(db).await, repo, issue)
        .await
        .unwrap();
}

/// The owner answers an item by hand.
async fn answer_by_hand(db: &TestDb, id: i64, answer: &str) -> Result<(), sqlx::Error> {
    sqlx::query("update inbox_items set answer = $2, answered_at = now() where id = $1")
        .bind(id)
        .bind(answer)
        .execute(&db.pool)
        .await
        .map(|_| ())
}

/// An item as the author check of #183 raises it.
async fn item_of_183(db: &TestDb, repo: i64, reason: &str) -> i64 {
    sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options, repo_id) \
         values ('exception', 'issue #7', $1, 'b', '{ok}', $2) returning id",
    )
    .bind(format!("Issue #7 is left alone: {reason}"))
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn f209_the_left_alone_item_is_raised_once() {
    let (db, id) = with_repo().await;
    let raised = raise(&mut *conn(&db).await, id, 7).await.expect("raised");
    assert_eq!(raise(&mut *conn(&db).await, id, 7).await, None);
    // Another reason, so another title, is still the same issue.
    let again = adoptions::raise_left_alone(
        &mut *conn(&db).await,
        id,
        7,
        "Issue #7 is left alone: changed by another",
        "other",
    )
    .await
    .unwrap();
    assert_eq!(again, None);
    let all = items(&db).await;
    assert_eq!(all.len(), 1, "{all:?}");
    let item = &all[0];
    assert_eq!(item.id, raised);
    assert_eq!(item.kind, "exception");
    assert_eq!(item.subject, "issue #7");
    assert_eq!(item.title, TITLE);
    assert_eq!(item.body, BODY);
    assert!(item.options.contains(&"ok".into()), "{item:?}");
    assert_eq!(item.answer, None);
    assert_eq!(item.repo_id, Some(id));
    db.drop().await;
}

#[tokio::test]
async fn f209_each_repository_and_issue_has_its_own_left_alone_item() {
    let (db, id) = with_repo().await;
    let other = repo(&db, "s").await;
    for (repo, issue) in [(id, 11), (id, 1), (other, 1)] {
        let raised = raise(&mut *conn(&db).await, repo, issue).await;
        assert!(raised.is_some(), "repository {repo}, issue {issue}");
    }
    assert_eq!(open_items(&db).await.len(), 3);
    close(&db, id, 1, "owner").await;
    let open: Vec<(Option<i64>, String)> = open_items(&db)
        .await
        .into_iter()
        .map(|i| (i.repo_id, i.subject))
        .collect();
    assert_eq!(
        open,
        [
            (Some(id), "issue #11".to_string()),
            (Some(other), "issue #1".to_string())
        ]
    );
    db.drop().await;
}

#[tokio::test]
async fn f209_two_passes_at_the_same_time_raise_one_item() {
    let (db, id) = with_repo().await;
    let pass = || async {
        let mut tx = db.pool.begin().await.unwrap();
        let raised = raise(&mut tx, id, 7).await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        tx.commit().await.unwrap();
        raised
    };
    let (a, b) = tokio::join!(pass(), pass());
    assert_eq!(
        usize::from(a.is_some()) + usize::from(b.is_some()),
        1,
        "{a:?} {b:?}"
    );
    assert_eq!(items(&db).await.len(), 1);
    db.drop().await;
}

#[tokio::test]
async fn f209_the_item_is_not_raised_again_after_the_owner_answered_it() {
    let (db, id) = with_repo().await;
    let raised = raise(&mut *conn(&db).await, id, 7).await.expect("raised");
    assert!(
        answer_by_hand(&db, raised, "bogus").await.is_err(),
        "the database refuses an answer that is not an option"
    );
    answer_by_hand(&db, raised, "ok").await.unwrap();
    assert_eq!(raise(&mut *conn(&db).await, id, 7).await, None);
    assert_eq!(items(&db).await.len(), 1);
    // Answering by hand adopts nothing.
    assert_eq!(read(&db, id, 7).await, None);
    db.drop().await;
}

#[tokio::test]
async fn f209_closing_answers_the_open_item_adopted_by_the_given_author() {
    for by in ["owner", "bureau42"] {
        let (db, id) = with_repo().await;
        let raised = raise(&mut *conn(&db).await, id, 7).await.expect("raised");
        close(&db, id, 7, by).await;
        let all = items(&db).await;
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].id, raised);
        assert_eq!(all[0].answer.as_deref(), Some("adopted"));
        assert!(all[0].options.contains(&"adopted".into()), "{all:?}");
        assert_eq!(all[0].answered_by, by);
        assert!(all[0].answered, "answered_at is set");
        db.drop().await;
    }
}

#[tokio::test]
async fn f209_closing_leaves_an_answered_item_and_an_issue_without_one_alone() {
    let (db, id) = with_repo().await;
    close(&db, id, 7, "owner").await;
    assert_eq!(items(&db).await, []);
    let raised = raise(&mut *conn(&db).await, id, 7).await.expect("raised");
    answer_by_hand(&db, raised, "ok").await.unwrap();
    let before = items(&db).await;
    close(&db, id, 7, "bureau42").await;
    let after = items(&db).await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].answer, before[0].answer);
    assert_eq!(after[0].answered_by, "owner");
    db.drop().await;
}

#[tokio::test]
async fn f209_the_item_is_raised_again_after_it_is_closed_and_forgotten() {
    let (db, id) = with_repo().await;
    raise(&mut *conn(&db).await, id, 7).await.expect("raised");
    close(&db, id, 7, "owner").await;
    forget(&db, id, 7).await;
    let second = raise(&mut *conn(&db).await, id, 7).await.expect("again");
    let open = open_items(&db).await;
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].id, second);
    assert_eq!(open[0].subject, "issue #7");
    assert_eq!(raise(&mut *conn(&db).await, id, 7).await, None, "once more");
    db.drop().await;
}

#[tokio::test]
async fn f209_forgetting_lets_an_item_the_owner_answered_be_raised_again() {
    let (db, id) = with_repo().await;
    let other = repo(&db, "s").await;
    for (repo, issue) in [(id, 7), (id, 8), (other, 7)] {
        let raised = raise(&mut *conn(&db).await, repo, issue).await.unwrap();
        answer_by_hand(&db, raised, "ok").await.unwrap();
    }
    forget(&db, id, 7).await;
    assert!(raise(&mut *conn(&db).await, id, 7).await.is_some());
    assert_eq!(raise(&mut *conn(&db).await, id, 8).await, None);
    assert_eq!(raise(&mut *conn(&db).await, other, 7).await, None);
    db.drop().await;
}

#[tokio::test]
async fn f209_an_item_the_author_check_raised_counts_as_told() {
    for reason in ["not the owner's", "changed by another"] {
        let (db, id) = with_repo().await;
        let old = item_of_183(&db, id, reason).await;
        assert_eq!(raise(&mut *conn(&db).await, id, 7).await, None, "{reason}");
        answer_by_hand(&db, old, "ok").await.unwrap();
        assert_eq!(raise(&mut *conn(&db).await, id, 7).await, None, "{reason}");
        assert_eq!(items(&db).await.len(), 1);
        forget(&db, id, 7).await;
        assert!(raise(&mut *conn(&db).await, id, 7).await.is_some());
        db.drop().await;
    }
}

#[tokio::test]
async fn f209_closing_adds_adopted_to_the_items_the_author_check_raised() {
    let (db, id) = with_repo().await;
    // #183 raises one item per reason, so an issue can have two.
    item_of_183(&db, id, "not the owner's").await;
    item_of_183(&db, id, "changed by another").await;
    close(&db, id, 7, "owner").await;
    let all = items(&db).await;
    assert_eq!(all.len(), 2, "{all:?}");
    for item in all {
        assert_eq!(item.answer.as_deref(), Some("adopted"), "{item:?}");
        assert!(item.options.contains(&"ok".into()), "{item:?}");
        assert!(item.options.contains(&"adopted".into()), "{item:?}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f209_the_item_is_raised_closed_and_forgotten_in_the_callers_transaction() {
    let (db, id) = with_repo().await;
    let mut tx = db.pool.begin().await.unwrap();
    assert!(raise(&mut tx, id, 7).await.is_some());
    tx.rollback().await.unwrap();
    assert_eq!(items(&db).await, [], "the raise was rolled back");

    raise(&mut *conn(&db).await, id, 7).await.expect("raised");
    let before = items(&db).await;
    let mut tx = db.pool.begin().await.unwrap();
    adoptions::close_left_alone(&mut tx, id, 7, "owner")
        .await
        .unwrap();
    adoptions::forget_left_alone(&mut tx, id, 7).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(items(&db).await, before, "close and forget rolled back");
    assert_eq!(
        raise(&mut *conn(&db).await, id, 7).await,
        None,
        "still told"
    );
    db.drop().await;
}
