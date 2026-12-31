//! F179 story `review`: the critical list, the list of all decisions, keep and undo requests.

use b42_auto::classify::Case;
use b42_auto::review::{
    Decision, Review, all_decisions, case_name, critical_list, keep, list_opened, undo,
};
use b42_auto::switch;
use b42_testdb::TestSchema;
use sqlx::PgPool;

async fn setup() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("review").await;
    let pool = b42_store::connect(&schema.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    (schema, pool)
}

/// What a test chooses of a record; the texts are made from `tag`.
#[derive(Clone, Copy)]
struct Record {
    tag: &'static str,
    case: Case,
    answer: &'static str,
    critical: bool,
    period: i64,
}

fn record(tag: &'static str, case: Case, answer: &'static str) -> Record {
    Record {
        tag,
        case,
        answer,
        critical: true,
        period: 1,
    }
}

impl Record {
    fn not_critical(self) -> Record {
        Record {
            critical: false,
            ..self
        }
    }

    fn in_period(self, period: i64) -> Record {
        Record { period, ..self }
    }

    /// The decision the lists show for this record.
    fn shown(&self, number: i64, review: Option<Review>, offers_undo: bool) -> Decision {
        Decision {
            number,
            asked: format!("question {}", self.tag),
            answer: self.answer.to_owned(),
            why: format!("why {}", self.tag),
            undo: format!("undo {}", self.tag),
            review,
            offers_undo,
        }
    }
}

/// Insert the record, without an item: a record outlives its item. Gives its number.
async fn insert(pool: &PgPool, r: Record) -> i64 {
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, \
         undo, critical) \
         values ($1, 1, $2, 'a thing', $3, $4, $5, $6, $7) returning number",
    )
    .bind(r.period)
    .bind(case_name(r.case))
    .bind(format!("question {}", r.tag))
    .bind(r.answer)
    .bind(format!("why {}", r.tag))
    .bind(format!("undo {}", r.tag))
    .bind(r.critical)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Write the row anew, so that the order of the table is not the order of the numbers.
async fn rewrite(pool: &PgPool, number: i64) {
    sqlx::query("update auto_decisions set why = why where number = $1")
        .bind(number)
        .execute(pool)
        .await
        .unwrap();
}

fn numbers(list: &[Decision]) -> Vec<i64> {
    list.iter().map(|d| d.number).collect()
}

/// `review` and `unmark_asked` of the record.
async fn marks(pool: &PgPool, number: i64) -> (Option<String>, bool) {
    sqlx::query_as("select review, unmark_asked from auto_decisions where number = $1")
        .bind(number)
        .fetch_one(pool)
        .await
        .unwrap()
}

type Undo = (i64, String, Option<i64>, Option<String>);

async fn undos(pool: &PgPool) -> Vec<Undo> {
    sqlx::query_as("select decision, state, revert_pr, failure from auto_undos order by decision")
        .fetch_all(pool)
        .await
        .unwrap()
}

fn requested(number: i64) -> Undo {
    (number, "requested".to_owned(), None, None)
}

#[tokio::test]
async fn f179_the_critical_list_shows_open_critical_decisions_of_all_periods_in_order() {
    let (_schema, pool) = setup().await;
    assert_eq!(critical_list(&pool).await.unwrap(), vec![]);

    let first = record("first", Case::Intent, "approve");
    let quiet = record("quiet", Case::Retry, "retry").not_critical();
    let kept = record("kept", Case::Cut, "approve");
    let undone = record("undone", Case::ProtectedPath, "approve");
    let second = record("second", Case::OpenQuestion, "B").in_period(2);
    let third = record("third", Case::Deploy, "approve").in_period(3);

    let n_first = insert(&pool, first).await;
    insert(&pool, quiet).await;
    let n_kept = insert(&pool, kept).await;
    let n_undone = insert(&pool, undone).await;
    let n_second = insert(&pool, second).await;
    let n_third = insert(&pool, third).await;
    sqlx::query(
        "insert into auto_mode (period, on_since, ends_at) \
         values (3, now(), now() + interval '1 hour')",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (number, review) in [(n_kept, "kept"), (n_undone, "undone")] {
        sqlx::query("update auto_decisions set review = $2 where number = $1")
            .bind(number)
            .bind(review)
            .execute(&pool)
            .await
            .unwrap();
    }
    rewrite(&pool, n_first).await;

    assert_eq!(
        critical_list(&pool).await.unwrap(),
        vec![
            first.shown(n_first, None, true),
            second.shown(n_second, None, true),
            third.shown(n_third, None, false),
        ]
    );
}

#[tokio::test]
async fn f179_the_list_of_all_decisions_shows_every_record_in_order() {
    let (_schema, pool) = setup().await;
    assert_eq!(all_decisions(&pool).await.unwrap(), vec![]);

    let first = record("first", Case::Intent, "send back");
    let quiet = record("quiet", Case::Retry, "retry").not_critical();
    let kept = record("kept", Case::Cut, "approve");
    let undone = record("undone", Case::ProtectedPath, "approve").in_period(2);
    let deploy = record("deploy", Case::Deploy, "approve").in_period(2);
    let deny = record("deny", Case::Permission, "deny")
        .not_critical()
        .in_period(3);

    let n_first = insert(&pool, first).await;
    let n_quiet = insert(&pool, quiet).await;
    let n_kept = insert(&pool, kept).await;
    let n_undone = insert(&pool, undone).await;
    let n_deploy = insert(&pool, deploy).await;
    let n_deny = insert(&pool, deny).await;
    for (number, review) in [(n_kept, "kept"), (n_undone, "undone")] {
        sqlx::query("update auto_decisions set review = $2 where number = $1")
            .bind(number)
            .bind(review)
            .execute(&pool)
            .await
            .unwrap();
    }
    rewrite(&pool, n_first).await;

    let all = all_decisions(&pool).await.unwrap();
    assert_eq!(
        numbers(&all),
        [n_first, n_quiet, n_kept, n_undone, n_deploy, n_deny]
    );
    assert_eq!(all[0], first.shown(n_first, None, true));
    assert_eq!(all[1], quiet.shown(n_quiet, None, true));
    // Whether a reviewed decision still offers undo is not pinned.
    for (got, want) in [
        (&all[2], kept.shown(n_kept, Some(Review::Kept), true)),
        (&all[3], undone.shown(n_undone, Some(Review::Undone), true)),
    ] {
        let want = Decision {
            offers_undo: got.offers_undo,
            ..want
        };
        assert_eq!(*got, want);
    }
    assert_eq!(all[4], deploy.shown(n_deploy, None, false));
    assert_eq!(all[5], deny.shown(n_deny, None, false));
}

#[tokio::test]
async fn f179_keep_marks_the_decision_as_the_owners() {
    let (_schema, pool) = setup().await;
    let cases = [
        record("intent", Case::Intent, "approve"),
        record("cut", Case::Cut, "send back"),
        record("path", Case::ProtectedPath, "approve"),
        record("retry", Case::Retry, "retry"),
        record("deploy", Case::Deploy, "approve"),
        record("deny", Case::Permission, "deny"),
    ];
    let mut inserted = Vec::new();
    for r in cases {
        inserted.push(insert(&pool, r).await);
    }
    let other = insert(&pool, record("other", Case::Intent, "approve")).await;

    for &number in &inserted {
        keep(&pool, number).await.unwrap();
        // Only an open question has an unconfirmed mark in a document.
        assert_eq!(marks(&pool, number).await, (Some("kept".into()), false));
    }

    assert_eq!(marks(&pool, other).await, (None, false));
    assert_eq!(numbers(&critical_list(&pool).await.unwrap()), [other]);
    let all = all_decisions(&pool).await.unwrap();
    assert_eq!(all.len(), inserted.len() + 1);
    for d in all {
        let want = (d.number != other).then_some(Review::Kept);
        assert_eq!(d.review, want, "decision {}", d.number);
    }
    assert_eq!(undos(&pool).await, vec![]);
}

#[tokio::test]
async fn f179_keep_of_an_open_question_asks_for_the_unconfirmed_mark_to_be_removed() {
    let (_schema, pool) = setup().await;
    let number = insert(&pool, record("kept", Case::OpenQuestion, "B")).await;
    let other = insert(&pool, record("other", Case::OpenQuestion, "A")).await;

    keep(&pool, number).await.unwrap();

    assert_eq!(marks(&pool, number).await, (Some("kept".into()), true));
    assert_eq!(marks(&pool, other).await, (None, false));
}

#[tokio::test]
async fn f179_a_decision_that_is_not_critical_can_be_kept_from_the_list_of_all() {
    let (_schema, pool) = setup().await;
    let retry = record("retry", Case::Retry, "retry").not_critical();
    let number = insert(&pool, retry).await;
    assert_eq!(critical_list(&pool).await.unwrap(), vec![]);
    assert_eq!(numbers(&all_decisions(&pool).await.unwrap()), [number]);

    keep(&pool, number).await.unwrap();

    assert_eq!(critical_list(&pool).await.unwrap(), vec![]);
    let all = all_decisions(&pool).await.unwrap();
    assert_eq!(numbers(&all), [number]);
    assert_eq!(all[0].review, Some(Review::Kept));
    assert_eq!(marks(&pool, number).await, (Some("kept".into()), false));
}

#[tokio::test]
async fn f179_undo_records_a_request_and_takes_the_decision_off_the_critical_list() {
    let (_schema, pool) = setup().await;
    let cases = [
        record("intent", Case::Intent, "approve"),
        record("cut", Case::Cut, "send back"),
        record("question", Case::OpenQuestion, "B"),
        record("path", Case::ProtectedPath, "approve"),
        record("retry", Case::Retry, "retry").not_critical(),
    ];
    let mut inserted = Vec::new();
    for r in cases {
        inserted.push(insert(&pool, r).await);
    }
    let other = insert(&pool, record("other", Case::Intent, "approve")).await;

    for &number in &inserted {
        undo(&pool, number).await.unwrap();
        assert_eq!(marks(&pool, number).await, (Some("undone".into()), false));
    }

    let want: Vec<Undo> = inserted.iter().map(|&n| requested(n)).collect();
    assert_eq!(undos(&pool).await, want);
    assert_eq!(marks(&pool, other).await, (None, false));
    assert_eq!(numbers(&critical_list(&pool).await.unwrap()), [other]);
    for d in all_decisions(&pool).await.unwrap() {
        let want = (d.number != other).then_some(Review::Undone);
        assert_eq!(d.review, want, "decision {}", d.number);
    }
}

/// `undo` of this record is refused and changes nothing, and `keep` still works.
async fn assert_only_keep(pool: &PgPool, r: Record) {
    let number = insert(pool, r).await;

    let refusal = undo(pool, number).await.expect_err(r.tag);
    let refusal = format!("{refusal:#}");
    assert!(refusal.contains("keep"), "does not offer keep: {refusal}");
    assert_eq!(undos(pool).await, vec![]);
    assert_eq!(marks(pool, number).await, (None, false));
    let listed = critical_list(pool).await.unwrap();
    assert!(numbers(&listed).contains(&number));

    keep(pool, number).await.unwrap();
    assert_eq!(marks(pool, number).await, (Some("kept".into()), false));
}

#[tokio::test]
async fn f179_undo_of_a_deploy_is_refused_and_only_keep_is_offered() {
    let (_schema, pool) = setup().await;
    assert_only_keep(&pool, record("deploy", Case::Deploy, "approve")).await;
}

#[tokio::test]
async fn f179_undo_of_a_deny_is_refused_and_only_keep_is_offered() {
    let (_schema, pool) = setup().await;
    assert_only_keep(&pool, record("deny", Case::Permission, "deny")).await;
}

#[tokio::test]
async fn f179_keep_and_undo_of_an_unknown_number_are_refused() {
    let (_schema, pool) = setup().await;
    let number = insert(&pool, record("only", Case::Intent, "approve")).await;

    assert!(keep(&pool, number + 1).await.is_err());
    assert!(undo(&pool, number + 1).await.is_err());

    assert_eq!(marks(&pool, number).await, (None, false));
    assert_eq!(undos(&pool).await, vec![]);
}

async fn opened_at(pool: &PgPool) -> Option<f64> {
    sqlx::query_scalar("select extract(epoch from list_opened_at)::float8 from auto_mode")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn now(pool: &PgPool) -> f64 {
    sqlx::query_scalar("select extract(epoch from clock_timestamp())::float8")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn f179_opening_the_list_is_remembered() {
    let (_schema, pool) = setup().await;
    switch::on(&pool, Some(std::time::Duration::from_secs(3600)))
        .await
        .unwrap();
    switch::off(&pool).await.unwrap();
    assert_eq!(opened_at(&pool).await, None);
    let state = switch::state(&pool).await.unwrap();

    let mut last = 0.0;
    for _ in 0..2 {
        let before = now(&pool).await;
        list_opened(&pool).await.unwrap();
        let after = now(&pool).await;

        let at = opened_at(&pool).await.expect("the time is remembered");
        assert!(
            at >= before - 0.001 && at <= after + 0.001,
            "{at} is not in {before}..{after}"
        );
        assert!(at > last, "opening again does not move the time");
        last = at;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(switch::state(&pool).await.unwrap(), state);
    assert!(!switch::is_on(&pool).await.unwrap());
}

#[tokio::test]
async fn f179_opening_the_list_before_auto_mode_was_ever_on_switches_nothing_on() {
    let (_schema, pool) = setup().await;

    list_opened(&pool).await.unwrap();

    assert_eq!(switch::state(&pool).await.unwrap(), None);
}
