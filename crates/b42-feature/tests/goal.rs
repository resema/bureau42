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

// G4 B4 (SYS-52): the goal pass closes a goal when Q6 A holds and reopens it when it stops.

mod pass {
    use super::*;
    use b42_bug::fakes::{Fake, ci_green, ci_red};
    use b42_bug::ports::CiStatus;
    use b42_feature::goal::{self, Change};

    async fn state_of(db: &TestDb, goal: i64) -> (String, bool, bool) {
        sqlx::query_as(
            "select state, closed_at is not null, reopened_at is not null from goals \
             where id = $1",
        )
        .bind(goal)
        .fetch_one(&db.pool)
        .await
        .unwrap()
    }

    async fn feature_in(db: &TestDb, goal: i64, issue: i32, state: &str) -> i64 {
        let (repo,): (i64,) = sqlx::query_as("select id from repos limit 1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        store::insert_new(&db.pool, repo, issue, "t", "b")
            .await
            .unwrap();
        let (id,): (i64,) = sqlx::query_as("select id from features where issue_number = $1")
            .bind(issue)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        sqlx::query("update features set state = $2, goal_id = $3 where id = $1")
            .bind(id)
            .bind(state)
            .bind(goal)
            .execute(&db.pool)
            .await
            .unwrap();
        id
    }

    #[test]
    fn sys52_the_feature_part_of_the_rule() {
        let cases: &[(&[&str], bool)] = &[
            (&[], false),
            (&["accepted"], true),
            (&["accepted", "accepted"], true),
            (&["accepted", "built"], false),
            (&["accepted", "building"], false),
            (&["accepted", "idea"], false),
            (&["accepted", "exception"], false),
            (&["built"], false),
            // A dropped feature does not count (ADR-0018); all dropped leaves nothing accepted.
            (&["dropped"], false),
            (&["accepted", "dropped"], true),
        ];
        for (states, want) in cases {
            assert_eq!(goal::features_reached(states), *want, "{states:?}");
        }
    }

    #[tokio::test]
    async fn sys52_a_goal_closes_and_reopens_with_its_features_and_main() {
        let db = db_with_features(0).await;
        let fake = Fake::default();
        let g = goal::create(&db.pool, "G", "It works.").await.unwrap();
        let open = ("open".to_owned(), false, false);

        // No feature: stays open.
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());
        assert_eq!(state_of(&db, g).await, open);

        // Mixed: one accepted, one built: stays open.
        feature_in(&db, g, 1, "accepted").await;
        let b = feature_in(&db, g, 2, "built").await;
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());
        assert_eq!(state_of(&db, g).await, open);

        // All accepted: closes, and the time is stored.
        sqlx::query("update features set state = 'accepted' where id = $1")
            .bind(b)
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(
            goal::pass(&db.pool, &fake).await.unwrap(),
            vec![(g, Change::Closed)]
        );
        assert_eq!(state_of(&db, g).await, ("closed".into(), true, false));
        // A second pass changes nothing.
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());

        // A feature is added: reopens, closed_at cleared, reopened_at stored.
        let c = feature_in(&db, g, 3, "idea").await;
        assert_eq!(
            goal::pass(&db.pool, &fake).await.unwrap(),
            vec![(g, Change::Reopened)]
        );
        assert_eq!(state_of(&db, g).await, ("open".into(), false, true));

        // The new feature is dropped (the goal link goes with it): closes again.
        let f = store::get(&db.pool, c).await.unwrap().unwrap();
        let mut f = f;
        f.transition(b42_feature::State::Dropped).unwrap();
        store::save(&db.pool, &f).await.unwrap();
        assert_eq!(goal_of(&db, c).await, None);
        assert_eq!(
            goal::pass(&db.pool, &fake).await.unwrap(),
            vec![(g, Change::Closed)]
        );

        // Main goes red: reopens. Pending: no change either way. Green again: closes.
        fake.with(|s| s.main_ci = ci_red(vec![]));
        assert_eq!(
            goal::pass(&db.pool, &fake).await.unwrap(),
            vec![(g, Change::Reopened)]
        );
        fake.with(|s| s.main_ci = CiStatus::Pending);
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());
        assert_eq!(state_of(&db, g).await.0, "open");
        fake.with(|s| s.main_ci = ci_green());
        assert_eq!(
            goal::pass(&db.pool, &fake).await.unwrap(),
            vec![(g, Change::Closed)]
        );
        fake.with(|s| s.main_ci = CiStatus::Pending);
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());
        assert_eq!(state_of(&db, g).await.0, "closed");
    }

    #[tokio::test]
    async fn sys52_a_goal_whose_features_were_all_dropped_stays_open() {
        let db = db_with_features(0).await;
        let fake = Fake::default();
        let g = goal::create(&db.pool, "G", "It works.").await.unwrap();
        let a = feature_in(&db, g, 1, "built").await;
        let mut f = store::get(&db.pool, a).await.unwrap().unwrap();
        f.transition(b42_feature::State::Dropped).unwrap();
        store::save(&db.pool, &f).await.unwrap();
        assert!(goal::pass(&db.pool, &fake).await.unwrap().is_empty());
        assert_eq!(state_of(&db, g).await.0, "open");
    }
}

#[tokio::test]
async fn g4_b6_a_goal_with_features_is_all_or_nothing() {
    let db = db_with_features(3).await;
    goal::create(&db.pool, "Old", "o").await.unwrap();
    goal::add(&db.pool, 1, 2).await.unwrap();

    // Features with and without a goal go into the new one in one transaction.
    let id = goal::create_with(&db.pool, "New", "n", &[1, 2])
        .await
        .unwrap();
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("New"));
    assert_eq!(goal_of(&db, 2).await.as_deref(), Some("New"), "moved");
    assert_eq!(goal_of(&db, 3).await, None);
    assert!(id > 1);

    // A dropped feature, or one that does not exist, refuses everything: not even the goal.
    sqlx::query("update features set state = 'dropped', goal_id = null where id = 3")
        .execute(&db.pool)
        .await
        .unwrap();
    let e = goal::create_with(&db.pool, "Other", "x", &[1, 3])
        .await
        .unwrap_err()
        .to_string();
    assert!(e == "demo#3 is dropped; it has no goal", "{e}");
    assert!(
        goal::create_with(&db.pool, "Other", "x", &[99])
            .await
            .is_err()
    );
    assert_eq!(goal_of(&db, 1).await.as_deref(), Some("New"), "untouched");
    let names: Vec<String> = goal::list(&db.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|g| g.name)
        .collect();
    assert_eq!(names, ["Old", "New"], "no goal Other was left behind");

    // No features: just the goal.
    goal::create_with(&db.pool, "Empty", "e", &[])
        .await
        .unwrap();
    db.drop().await;
}
