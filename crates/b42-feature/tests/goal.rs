//! SYS-50, SYS-51: goals as tags; a feature has at most one goal.

mod common;

use b42_feature::{goal, store};
use common::TestDb;

async fn db_with_features(n: i32) -> TestDb {
    let db = TestDb::migrated().await;
    let (repo_id,): (i64,) =
        sqlx::query_as("insert into repos (name, github) values ('demo', 'o/demo') returning id")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    for issue in 1..=n {
        store::insert_new(&db.pool, repo_id, issue, "t", "b")
            .await
            .unwrap();
    }
    db
}

async fn goal_of(db: &TestDb, feature: i64) -> Option<String> {
    sqlx::query_scalar(
        "select g.name from features f left join goals g on g.id = f.goal_id where f.id = $1",
    )
    .bind(feature)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys50_a_new_goal_is_open_and_names_are_unique() {
    let db = db_with_features(0).await;
    goal::create(&db.pool, " Invoices ", "Invoices can be wrapped.")
        .await
        .unwrap();
    let gs = goal::list(&db.pool).await.unwrap();
    assert_eq!(gs.len(), 1);
    assert_eq!(
        (gs[0].name.as_str(), gs[0].state.as_str()),
        ("Invoices", "open")
    );
    assert_eq!(gs[0].features, 0);
    assert!(goal::create(&db.pool, "Invoices", "again").await.is_err());
    assert!(goal::create(&db.pool, "  ", "d").await.is_err());
    assert!(goal::create(&db.pool, "x", "  ").await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys50_a_feature_has_at_most_one_goal() {
    let db = db_with_features(2).await;
    goal::create(&db.pool, "A", "a").await.unwrap();
    goal::create(&db.pool, "B", "b").await.unwrap();
    assert_eq!(goal_of(&db, 1).await, None, "a feature may have no goal");

    goal::add(&db.pool, 1, 1).await.unwrap();
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("A"));
    let e = goal::add(&db.pool, 2, 1).await.unwrap_err().to_string();
    assert!(e.contains("already in goal") && e.contains("move"), "{e}");
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("A"));

    goal::move_to(&db.pool, 2, 1).await.unwrap();
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("B"));
    assert!(goal::move_to(&db.pool, 2, 1).await.is_err(), "same goal");
    let e = goal::move_to(&db.pool, 1, 2).await.unwrap_err();
    assert!(e.to_string().contains("no goal"), "{e}");

    let counts: Vec<(String, i64)> = goal::list(&db.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|g| (g.name, g.features))
        .collect();
    assert_eq!(counts, [("A".to_string(), 0), ("B".to_string(), 1)]);
    db.drop().await;
}

#[tokio::test]
async fn sys51_unknown_goal_unknown_feature_and_dropped_feature_are_refused() {
    let db = db_with_features(1).await;
    goal::create(&db.pool, "A", "a").await.unwrap();
    assert!(goal::add(&db.pool, 99, 1).await.is_err());
    assert!(goal::add(&db.pool, 1, 99).await.is_err());
    sqlx::query("update features set state = 'dropped'")
        .execute(&db.pool)
        .await
        .unwrap();
    let e = goal::add(&db.pool, 1, 1).await.unwrap_err();
    assert!(e.to_string().contains("dropped"), "{e}");
    db.drop().await;
}

#[tokio::test]
async fn sys51_rename_keeps_the_features_and_refuses_a_taken_name() {
    let db = db_with_features(1).await;
    goal::create(&db.pool, "A", "a").await.unwrap();
    goal::create(&db.pool, "B", "b").await.unwrap();
    goal::add(&db.pool, 1, 1).await.unwrap();
    goal::rename(&db.pool, 1, "Alpha").await.unwrap();
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("Alpha"));
    assert!(goal::rename(&db.pool, 1, "B").await.is_err());
    assert!(goal::rename(&db.pool, 99, "C").await.is_err());
    assert!(goal::rename(&db.pool, 1, " ").await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys50_dropping_a_feature_clears_its_goal_and_it_cannot_be_added_again() {
    let db = db_with_features(2).await;
    goal::create(&db.pool, "A", "a").await.unwrap();
    goal::add(&db.pool, 1, 1).await.unwrap();
    goal::add(&db.pool, 1, 2).await.unwrap();
    // A built feature may be dropped (owner, 2026-12-25); save clears the link with the drop.
    sqlx::query("update features set state = 'built' where id = 1")
        .execute(&db.pool)
        .await
        .unwrap();
    let mut f = store::get(&db.pool, 1).await.unwrap().unwrap();
    f.transition(b42_feature::State::Dropped).unwrap();
    store::save(&db.pool, &f).await.unwrap();
    assert_eq!(goal_of(&db, 1).await, None);
    assert_eq!(goal_of(&db, 2).await.as_deref(), Some("A"));
    assert_eq!(goal::list(&db.pool).await.unwrap()[0].features, 1);
    assert!(goal::add(&db.pool, 1, 1).await.is_err());
    // The column check backs it up: a raw drop that keeps the link is refused.
    assert!(
        sqlx::query("update features set state = 'dropped' where id = 2")
            .execute(&db.pool)
            .await
            .is_err()
    );
    db.drop().await;
}
