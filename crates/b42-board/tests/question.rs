//! An open question of a bug or feature, its stories and acceptance too, counts as waiting for
//! the owner in the panes (SYS-141).

mod common;

use b42_board::db::{load_db, load_steps};
use b42_board::steps::StepLine;
use common::TestDb;

/// A repository, bug `demo#16` in `red` and features `demo F21` (`intent-ok`) and `demo F22`
/// (`building`, with story `a`). No row has an inbox item of its own, and both features last
/// changed two hours ago.
async fn seed() -> TestDb {
    let db = TestDb::migrated().await;
    for sql in [
        "insert into repos (name, github) values ('demo', 'o/demo')",
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 16, 'rounding', 'red' from repos",
        "insert into features (repo_id, issue_number, title, state, updated_at) \
         select id, v.n, 't', v.st, now() - interval '2 hours' \
         from repos, (values (21, 'intent-ok'), (22, 'building')) v(n, st)",
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, state) \
         select id, 'a', 0, 'story a', '{}', '{x.rs}', 's', 'building' \
         from features where issue_number = 22",
    ] {
        db.exec(sql).await.unwrap();
    }
    db
}

/// An open `question` item with its row in `questions`, asked by the given work.
async fn ask(db: &TestDb, work: Work, step: &str) {
    let (subject, bug, feature, story) = match work {
        Work::Bug(n) => (format!("bug #{n}"), Some(n), None, None),
        Work::Feature(n) => (format!("feature #{n}"), None, Some(n), None),
        Work::Story(n, s) => (format!("feature #{n} story {s}"), None, Some(n), Some(s)),
        Work::Acceptance(n) => (format!("feature #{n} acceptance"), None, Some(n), None),
    };
    sqlx::query(
        "with item as (insert into inbox_items (kind, subject, title, options, repo_id) \
             select 'question', $1, 'Keep or drop the rows?', array['answer'], id from repos \
             returning id) \
         insert into questions (inbox_item_id, bug_id, feature_id, story_id, step, seq, question, \
                                path) \
         select item.id, (select id from bugs where issue_number = $2), \
                (select id from features where issue_number = $3), $4, $5, 1, \
                'Keep or drop the rows?', 'docs/handoff.md' from item",
    )
    .bind(subject)
    .bind(bug)
    .bind(feature)
    .bind(story)
    .bind(step)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[derive(Clone, Copy)]
enum Work {
    Bug(i32),
    Feature(i32),
    Story(i32, &'static str),
    Acceptance(i32),
}

async fn answer_all(db: &TestDb) {
    db.exec(
        "update inbox_items set answer = 'answer', note = 'Keep them.', answered_at = now() \
         where answer is null",
    )
    .await
    .unwrap();
}

/// Whether the item `reference` on the step `label` of a lane needs the owner.
fn needs_you(lane: &[StepLine], label: &str, reference: &str) -> bool {
    lane.iter()
        .find(|s| s.label == label)
        .unwrap()
        .items
        .iter()
        .find(|i| i.reference == reference)
        .unwrap_or_else(|| panic!("{reference} is not at {label}"))
        .needs_you
}

/// The references the "stuck over 1 h" line holds, and its count.
async fn stuck(db: &TestDb) -> (i64, Vec<String>) {
    let view = load_db(&db.pool).await.unwrap();
    let watch = view
        .watch
        .iter()
        .find(|w| w.label.starts_with("features stuck"))
        .unwrap();
    let mut refs: Vec<String> = if watch.count == 0 {
        Vec::new()
    } else {
        watch
            .holds
            .iter()
            .map(|h| h.split(" · ").next().unwrap().to_owned())
            .collect()
    };
    refs.sort();
    (watch.count, refs)
}

#[tokio::test]
async fn sys141_a_bug_with_only_an_open_question_waits_for_the_owner_until_answered() {
    let db = seed().await;
    ask(&db, Work::Bug(16), "reproduce").await;

    let v = load_steps(&db.pool).await.unwrap();
    assert!(needs_you(&v.bugs, "fix", "demo#16"));
    // The bug's question is no feature's.
    assert!(!needs_you(&v.features, "design", "demo F21"));
    assert!(!needs_you(&v.features, "building", "demo F22"));

    answer_all(&db).await;
    let v = load_steps(&db.pool).await.unwrap();
    assert!(!needs_you(&v.bugs, "fix", "demo#16"));
    db.drop().await;
}

#[tokio::test]
async fn sys141_a_feature_with_only_an_open_question_waits_for_the_owner_until_answered() {
    let db = seed().await;
    ask(&db, Work::Feature(21), "design").await;

    let v = load_steps(&db.pool).await.unwrap();
    assert!(needs_you(&v.features, "design", "demo F21"));
    // Another feature and the bug do not wait on it.
    assert!(!needs_you(&v.features, "building", "demo F22"));
    assert!(!needs_you(&v.bugs, "fix", "demo#16"));

    answer_all(&db).await;
    let v = load_steps(&db.pool).await.unwrap();
    assert!(!needs_you(&v.features, "design", "demo F21"));
    db.drop().await;
}

#[tokio::test]
async fn sys141_an_open_question_of_a_story_makes_its_feature_wait_for_the_owner() {
    let db = seed().await;
    ask(&db, Work::Story(22, "a"), "test").await;

    let v = load_steps(&db.pool).await.unwrap();
    assert!(needs_you(&v.features, "building", "demo F22"));
    assert!(!needs_you(&v.features, "design", "demo F21"));

    answer_all(&db).await;
    let v = load_steps(&db.pool).await.unwrap();
    assert!(!needs_you(&v.features, "building", "demo F22"));
    db.drop().await;
}

#[tokio::test]
async fn sys141_an_open_question_of_an_acceptance_makes_its_feature_wait_for_the_owner() {
    let db = seed().await;
    db.exec("update features set state = 'built' where issue_number = 22")
        .await
        .unwrap();
    ask(&db, Work::Acceptance(22), "accept").await;

    let v = load_steps(&db.pool).await.unwrap();
    assert!(needs_you(&v.features, "built", "demo F22"));

    answer_all(&db).await;
    let v = load_steps(&db.pool).await.unwrap();
    assert!(!needs_you(&v.features, "built", "demo F22"));
    db.drop().await;
}

#[tokio::test]
async fn sys141_a_feature_with_an_open_question_is_not_stuck_over_1_h_until_answered() {
    for (work, step) in [
        (Work::Feature(21), "design"),
        (Work::Story(21, "a"), "test"),
        (Work::Acceptance(21), "accept"),
    ] {
        let db = seed().await;
        ask(&db, work, step).await;
        assert_eq!(
            stuck(&db).await,
            (1, vec!["demo F22".to_owned()]),
            "open question of the {step} step"
        );

        answer_all(&db).await;
        assert_eq!(
            stuck(&db).await,
            (2, vec!["demo F21".to_owned(), "demo F22".to_owned()]),
            "answered question of the {step} step"
        );
        db.drop().await;
    }
}
