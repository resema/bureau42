//! F407 (SYS-210, SYS-215): where the chosen agent is kept and which one a run takes.

use b42_store::agent_choice::{self, Target};

mod common;
use common::TestDb;

/// A repository with feature 4 (stories 1 `a` and 2 `b`) and bug 7; returns the row ids.
async fn db() -> (TestDb, i64, i64) {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         select id, 4, 't', '', 'idea' from repos returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    for (i, story) in ["a", "b"].into_iter().enumerate() {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec, \
             state, n) values ($1, $2, $3, 't', '{}', '{}', '', 'waiting', $3 + 1)",
        )
        .bind(feature)
        .bind(story)
        .bind(i as i32)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let bug: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 't', 'recorded' from repos returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    (db, feature, bug)
}

#[tokio::test]
async fn f407_a_story_takes_its_own_choice_else_its_features_else_none() {
    let (db, feature, _) = db().await;
    let a = Target::Story(feature, "a".into());
    let b = Target::Story(feature, "b".into());
    let whole = Target::Feature(feature);
    let chosen = async |t: &Target| agent_choice::chosen(&db.pool, t).await.unwrap();

    assert_eq!(chosen(&a).await, None);
    agent_choice::set(&db.pool, &whole, Some("codex"))
        .await
        .unwrap();
    agent_choice::set(&db.pool, &a, Some("kimi")).await.unwrap();
    assert_eq!(chosen(&a).await.as_deref(), Some("kimi"));
    assert_eq!(chosen(&b).await.as_deref(), Some("codex"));
    assert_eq!(chosen(&whole).await.as_deref(), Some("codex"));
    assert_eq!(agent_choice::own(&db.pool, &b).await.unwrap(), None);
    // A story that is not there yet still runs on its feature's.
    let later = Target::Story(feature, "c".into());
    assert_eq!(chosen(&later).await.as_deref(), Some("codex"));

    agent_choice::set(&db.pool, &a, None).await.unwrap();
    agent_choice::set(&db.pool, &whole, None).await.unwrap();
    assert_eq!(chosen(&a).await, None);
    db.drop().await;
}

#[tokio::test]
async fn f407_a_bug_has_its_own_choice_and_unknown_things_are_refused() {
    let (db, feature, bug) = db().await;
    let target = Target::Bug(bug);
    agent_choice::set(&db.pool, &target, Some("claude"))
        .await
        .unwrap();
    assert_eq!(
        agent_choice::chosen(&db.pool, &target)
            .await
            .unwrap()
            .as_deref(),
        Some("claude")
    );
    let all = agent_choice::all(&db.pool).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[&target], "claude");

    assert!(
        agent_choice::set(&db.pool, &target, Some("gemini"))
            .await
            .is_err()
    );
    let missing = Target::Story(feature, "nope".into());
    assert!(
        agent_choice::set(&db.pool, &missing, Some("codex"))
            .await
            .is_err()
    );
    db.drop().await;
}

#[test]
fn f407_the_cycle_goes_through_every_agent_and_none() {
    let mut at = None;
    let mut seen = Vec::new();
    for _ in 0..4 {
        at = agent_choice::next(at);
        seen.push(at);
    }
    assert_eq!(seen, [Some("claude"), Some("codex"), Some("kimi"), None]);
}
