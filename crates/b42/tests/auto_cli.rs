//! `b42 auto on|off|review|keep|undo` through the built binary (F179 story `cli`).

use b42_auto::switch;
use b42_testdb::TestSchema;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::process::{Command, Output};

/// The number of the first record, unlike any other digits in a list.
const FIRST: i64 = 4711;

struct Env {
    pool: PgPool,
    schema: TestSchema,
}

async fn env(tag: &str) -> Env {
    let schema = TestSchema::create(&format!("acli_{tag}")).await;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query(&format!(
        "alter table auto_decisions alter column number restart with {FIRST}"
    ))
    .execute(&pool)
    .await
    .unwrap();
    Env { pool, schema }
}

impl Env {
    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn b42(e: &Env, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(args)
        .env("B42_DATABASE_URL", &e.schema.url)
        .output()
        .unwrap()
}

/// Run a command that must succeed; gives what it printed.
fn ok(e: &Env, args: &[&str]) -> String {
    let o = b42(e, args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap()
}

/// Run a command that must fail; gives what it said.
fn refused(e: &Env, args: &[&str]) -> String {
    let o = b42(e, args);
    assert!(!o.status.success(), "{args:?}: {o:?}");
    String::from_utf8(o.stderr).unwrap()
}

/// A recorded decision; its question, why and undo are made from `tag`.
#[derive(Clone, Copy)]
struct Record {
    tag: &'static str,
    case: &'static str,
    answer: &'static str,
    critical: bool,
}

const INTENT: Record = Record {
    tag: "intent-7a",
    case: "intent",
    answer: "approve",
    critical: true,
};

const QUESTION: Record = Record {
    tag: "question-7b",
    case: "question",
    answer: "option-postgres-7b",
    critical: true,
};

const DEPLOY: Record = Record {
    tag: "deploy-7c",
    case: "deploy",
    answer: "approve",
    critical: true,
};

const RETRY: Record = Record {
    tag: "retry-7d",
    case: "retry",
    answer: "retry",
    critical: false,
};

impl Record {
    fn asked(&self) -> String {
        format!("asked {}", self.tag)
    }

    /// The list shows this decision: number, question, answer, why and undo.
    fn assert_listed(&self, list: &str, number: i64) {
        for text in [
            number.to_string(),
            self.asked(),
            self.answer.to_owned(),
            format!("why {}", self.tag),
            format!("undo {}", self.tag),
        ] {
            assert!(list.contains(&text), "`{text}` is not in:\n{list}");
        }
    }

    fn assert_not_listed(&self, list: &str) {
        assert!(!list.contains(self.tag), "{} is in:\n{list}", self.tag);
    }
}

async fn insert(e: &Env, r: Record) -> i64 {
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, \
         undo, critical) \
         values (1, 1, $1, 'a thing', $2, $3, $4, $5, $6) returning number",
    )
    .bind(r.case)
    .bind(r.asked())
    .bind(r.answer)
    .bind(format!("why {}", r.tag))
    .bind(format!("undo {}", r.tag))
    .bind(r.critical)
    .fetch_one(&e.pool)
    .await
    .unwrap()
}

async fn review_of(e: &Env, number: i64) -> Option<String> {
    sqlx::query_scalar("select review from auto_decisions where number = $1")
        .bind(number)
        .fetch_one(&e.pool)
        .await
        .unwrap()
}

async fn undo_requests(e: &Env) -> Vec<(i64, String)> {
    sqlx::query_as("select decision, state from auto_undos order by decision")
        .fetch_all(&e.pool)
        .await
        .unwrap()
}

async fn periods(e: &Env) -> i64 {
    sqlx::query_scalar("select count(*) from auto_mode")
        .fetch_one(&e.pool)
        .await
        .unwrap()
}

/// How long the period of auto mode lasts, in seconds.
async fn lasting(e: &Env) -> f64 {
    sqlx::query_scalar("select extract(epoch from ends_at - on_since)::float8 from auto_mode")
        .fetch_one(&e.pool)
        .await
        .unwrap()
}

/// Let the time of the current period run out.
async fn run_out(e: &Env) {
    sqlx::query(
        "update auto_mode set on_since = now() - interval '2 minutes', \
         ends_at = now() - interval '1 minute'",
    )
    .execute(&e.pool)
    .await
    .unwrap();
    assert!(!switch::is_on(&e.pool).await.unwrap());
}

#[tokio::test]
async fn f179_on_for_a_time_switches_auto_mode_on_until_then() {
    for (tag, time, seconds) in [("on_h", "8h", 8.0 * 3600.0), ("on_m", "1m", 60.0)] {
        let e = env(tag).await;

        ok(&e, &["auto", "on", "--for", time]);

        assert!(switch::is_on(&e.pool).await.unwrap(), "{time}");
        let lasting = lasting(&e).await;
        assert!((lasting - seconds).abs() < 1.0, "{time}: {lasting} s");
        e.drop().await;
    }
}

#[tokio::test]
async fn f179_on_without_a_time_is_refused_and_says_why() {
    let e = env("no_for").await;

    let said = refused(&e, &["auto", "on"]);

    assert!(
        said.contains("--for") || said.contains("time"),
        "does not say why: {said}"
    );
    assert_eq!(periods(&e).await, 0);
    assert!(!switch::is_on(&e.pool).await.unwrap());
    e.drop().await;
}

#[tokio::test]
async fn f179_on_for_something_that_is_no_time_is_refused_and_says_why() {
    let e = env("bad_for").await;

    for time in ["0m", "soon"] {
        let said = refused(&e, &["auto", "on", "--for", time]);
        assert!(
            said.to_lowercase().contains("time"),
            "{time} does not say why: {said}"
        );
    }

    assert_eq!(periods(&e).await, 0);
    e.drop().await;
}

#[tokio::test]
async fn f179_off_switches_auto_mode_off_and_prints_the_critical_list() {
    let e = env("off").await;
    ok(&e, &["auto", "on", "--for", "8h"]);
    let intent = insert(&e, INTENT).await;
    let question = insert(&e, QUESTION).await;
    insert(&e, RETRY).await;

    let list = ok(&e, &["auto", "off"]);

    assert!(!switch::is_on(&e.pool).await.unwrap());
    INTENT.assert_listed(&list, intent);
    QUESTION.assert_listed(&list, question);
    RETRY.assert_not_listed(&list);
    assert_eq!(review_of(&e, intent).await, None);
    e.drop().await;
}

#[tokio::test]
async fn f179_review_lists_the_critical_decisions_with_question_answer_why_and_undo() {
    let e = env("review").await;
    ok(&e, &["auto", "on", "--for", "8h"]);
    let intent = insert(&e, INTENT).await;
    let question = insert(&e, QUESTION).await;
    insert(&e, RETRY).await;

    let list = ok(&e, &["auto", "review"]);

    INTENT.assert_listed(&list, intent);
    QUESTION.assert_listed(&list, question);
    RETRY.assert_not_listed(&list);
    // Looking at the list switches nothing.
    assert!(switch::is_on(&e.pool).await.unwrap());
    e.drop().await;
}

#[tokio::test]
async fn f179_review_works_after_the_time_ran_out() {
    let e = env("ran_out").await;
    ok(&e, &["auto", "on", "--for", "1m"]);
    let intent = insert(&e, INTENT).await;
    run_out(&e).await;

    let list = ok(&e, &["auto", "review"]);

    INTENT.assert_listed(&list, intent);
    assert!(!switch::is_on(&e.pool).await.unwrap());
    let opened: bool = sqlx::query_scalar("select list_opened_at is not null from auto_mode")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert!(opened, "opening the list is not remembered");
    e.drop().await;
}

#[tokio::test]
async fn f179_review_all_lists_every_recorded_decision() {
    let e = env("all").await;
    let intent = insert(&e, INTENT).await;
    let deploy = insert(&e, DEPLOY).await;
    let retry = insert(&e, RETRY).await;
    ok(&e, &["auto", "keep", &intent.to_string()]);

    let list = ok(&e, &["auto", "review", "--all"]);

    INTENT.assert_listed(&list, intent);
    DEPLOY.assert_listed(&list, deploy);
    RETRY.assert_listed(&list, retry);
    e.drop().await;
}

#[tokio::test]
async fn f179_keep_marks_the_decision_and_takes_it_off_the_critical_list() {
    let e = env("keep").await;
    let intent = insert(&e, INTENT).await;
    let question = insert(&e, QUESTION).await;

    ok(&e, &["auto", "keep", &intent.to_string()]);

    assert_eq!(review_of(&e, intent).await.as_deref(), Some("kept"));
    assert_eq!(review_of(&e, question).await, None);
    assert_eq!(undo_requests(&e).await, []);
    let list = ok(&e, &["auto", "review"]);
    INTENT.assert_not_listed(&list);
    QUESTION.assert_listed(&list, question);
    e.drop().await;
}

#[tokio::test]
async fn f179_a_decision_that_is_not_critical_is_kept_from_review_all_and_reads_as_the_owners() {
    let e = env("quiet").await;
    ok(&e, &["auto", "on", "--for", "8h"]);
    let retry = insert(&e, RETRY).await;
    ok(&e, &["auto", "off"]);

    RETRY.assert_not_listed(&ok(&e, &["auto", "review"]));
    let before = ok(&e, &["auto", "review", "--all"]);
    RETRY.assert_listed(&before, retry);
    assert!(before.contains("unconfirmed"), "{before}");
    assert!(!before.contains("the owner"), "{before}");

    ok(&e, &["auto", "keep", &retry.to_string()]);

    assert_eq!(review_of(&e, retry).await.as_deref(), Some("kept"));
    RETRY.assert_not_listed(&ok(&e, &["auto", "review"]));
    let after = ok(&e, &["auto", "review", "--all"]);
    RETRY.assert_listed(&after, retry);
    assert!(after.contains("the owner"), "{after}");
    assert!(!after.contains("unconfirmed"), "{after}");
    e.drop().await;
}

#[tokio::test]
async fn f179_undo_records_the_request_and_takes_the_decision_off_the_critical_list() {
    let e = env("undo").await;
    let intent = insert(&e, INTENT).await;
    let question = insert(&e, QUESTION).await;

    ok(&e, &["auto", "undo", &intent.to_string()]);

    assert_eq!(review_of(&e, intent).await.as_deref(), Some("undone"));
    assert_eq!(review_of(&e, question).await, None);
    assert_eq!(undo_requests(&e).await, [(intent, "requested".to_owned())]);
    let list = ok(&e, &["auto", "review"]);
    INTENT.assert_not_listed(&list);
    QUESTION.assert_listed(&list, question);
    e.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_deploy_is_refused_and_says_that_only_keep_is_offered() {
    let e = env("undo_dep").await;
    let deploy = insert(&e, DEPLOY).await;

    let said = refused(&e, &["auto", "undo", &deploy.to_string()]);

    assert!(said.contains("keep"), "does not say why: {said}");
    assert_eq!(review_of(&e, deploy).await, None);
    assert_eq!(undo_requests(&e).await, []);
    e.drop().await;
}

#[tokio::test]
async fn f179_a_second_review_is_refused_and_names_the_first() {
    let e = env("twice").await;
    let kept = insert(&e, INTENT).await;
    let undone = insert(&e, QUESTION).await;
    ok(&e, &["auto", "keep", &kept.to_string()]);
    ok(&e, &["auto", "undo", &undone.to_string()]);

    for (command, number, first) in [
        ("keep", kept, "already kept"),
        ("undo", kept, "already kept"),
        ("keep", undone, "already undone"),
        ("undo", undone, "already undone"),
    ] {
        let said = refused(&e, &["auto", command, &number.to_string()]);
        assert!(said.contains(first), "{command} {number}: {said}");
    }

    assert_eq!(review_of(&e, kept).await.as_deref(), Some("kept"));
    assert_eq!(review_of(&e, undone).await.as_deref(), Some("undone"));
    assert_eq!(undo_requests(&e).await, [(undone, "requested".to_owned())]);
    e.drop().await;
}

#[tokio::test]
async fn f179_keep_and_undo_of_an_unknown_number_are_refused_and_say_why() {
    let e = env("unknown").await;
    let intent = insert(&e, INTENT).await;
    let unknown = (intent + 1).to_string();

    for command in ["keep", "undo"] {
        let said = refused(&e, &["auto", command, &unknown]);
        assert!(said.contains("no decision"), "{command}: {said}");
        assert!(said.contains(&unknown), "{command}: {said}");
    }

    assert_eq!(review_of(&e, intent).await, None);
    assert_eq!(undo_requests(&e).await, []);
    e.drop().await;
}
