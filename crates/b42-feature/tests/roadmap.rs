//! Feature #149, story order-rules (ADR-0030): one rule for column and order.

use b42_feature::roadmap::{self, Column};
use b42_feature::{State, store};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

/// A migrated schema with the repositories `demo` and `other`. The pool is
/// wide enough for calls that run at the same time.
struct Db {
    pool: PgPool,
    demo: i64,
    other: i64,
    schema: TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = TestSchema::create("roadmap").await;
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let repo = "insert into repos (name, github) values ($1, $2) returning id";
        let demo = sqlx::query_scalar(repo)
            .bind("demo")
            .bind("o/demo")
            .fetch_one(&pool)
            .await
            .unwrap();
        let other = sqlx::query_scalar(repo)
            .bind("other")
            .bind("o/other")
            .fetch_one(&pool)
            .await
            .unwrap();
        Db {
            pool,
            demo,
            other,
            schema,
        }
    }

    /// Record an `idea` of `repo` for an issue; returns the feature's id.
    async fn idea(&self, repo: i64, issue: i32) -> i64 {
        store::insert_new(&self.pool, repo, issue, "t", "b")
            .await
            .unwrap();
        sqlx::query_scalar("select id from features where repo_id = $1 and issue_number = $2")
            .bind(repo)
            .bind(issue)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// An `idea` of `repo`, released to the end of `next`.
    async fn released(&self, repo: i64, issue: i32) -> i64 {
        let id = self.idea(repo, issue).await;
        roadmap::release(&self.pool, id).await.unwrap();
        id
    }

    async fn set_state(&self, id: i64, state: &str) {
        sqlx::query("update features set state = $2 where id = $1")
            .bind(id)
            .bind(state)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// As a claim would leave it: `started_at` set, the rest as it was.
    async fn start(&self, id: i64) {
        sqlx::query("update features set started_at = now() where id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn rank(&self, id: i64) -> Option<i64> {
        sqlx::query_scalar("select next_rank from features where id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn started(&self, id: i64) -> bool {
        sqlx::query_scalar("select started_at is not null from features where id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The column of the row as it is stored.
    async fn column(&self, id: i64) -> Option<Column> {
        let (state, started, ranked): (String, bool, bool) = sqlx::query_as(
            "select state, started_at is not null, next_rank is not null \
             from features where id = $1",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        roadmap::column(State::parse(&state).unwrap(), started, ranked)
    }

    async fn places(&self, ids: &[i64]) -> Vec<Option<i64>> {
        let mut places = vec![];
        for &id in ids {
            places.push(roadmap::place(&self.pool, id).await.unwrap());
        }
        places
    }

    /// Rank and start of every feature: what a refused call must leave alone.
    async fn snapshot(&self) -> Vec<(i64, String, Option<i64>, Option<String>)> {
        sqlx::query_as("select id, state, next_rank, started_at::text from features order by id")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn assert_has_started<T: std::fmt::Debug>(r: anyhow::Result<T>, feature: &str) {
    let e = r.unwrap_err().to_string();
    assert!(e.contains(&format!("{feature} has started")), "{e}");
}

/// A refusal or nothing to do is fine; a database error (a deadlock) is not.
fn assert_no_database_error(r: anyhow::Result<()>) {
    if let Err(e) = r {
        assert!(e.downcast_ref::<sqlx::Error>().is_none(), "{e:#}");
    }
}

// The column rules, the first that applies.

#[test]
fn f149_column_a_dropped_feature_is_not_shown() {
    for started in [false, true] {
        for ranked in [false, true] {
            assert_eq!(roadmap::column(State::Dropped, started, ranked), None);
        }
    }
}

#[test]
fn f149_column_an_accepted_feature_is_done() {
    for started in [false, true] {
        for ranked in [false, true] {
            assert_eq!(
                roadmap::column(State::Accepted, started, ranked),
                Some(Column::Done)
            );
        }
    }
}

#[test]
fn f149_column_started_or_not_idea_is_now() {
    for ranked in [false, true] {
        // Sent back at T1: an idea again, and still started.
        assert_eq!(
            roadmap::column(State::Idea, true, ranked),
            Some(Column::Now)
        );
        for state in State::ALL {
            if matches!(state, State::Idea | State::Accepted | State::Dropped) {
                continue;
            }
            for started in [false, true] {
                assert_eq!(
                    roadmap::column(state, started, ranked),
                    Some(Column::Now),
                    "{state:?} {started} {ranked}"
                );
            }
        }
    }
}

#[test]
fn f149_column_a_ranked_idea_is_next_and_any_other_is_later() {
    assert_eq!(
        roadmap::column(State::Idea, false, true),
        Some(Column::Next)
    );
    assert_eq!(
        roadmap::column(State::Idea, false, false),
        Some(Column::Later)
    );
}

// Release, park and the place in next.

#[tokio::test]
async fn f149_release_puts_a_feature_last_in_one_order_over_all_repositories() {
    let db = Db::new().await;
    let a = db.idea(db.demo, 24).await;
    let b = db.idea(db.other, 3).await;
    let c = db.idea(db.demo, 25).await;
    assert_eq!(db.column(a).await, Some(Column::Later));
    assert_eq!(db.places(&[a, b, c]).await, [None, None, None]);

    // Not the order of recording: the order of release.
    for id in [c, b, a] {
        roadmap::release(&db.pool, id).await.unwrap();
    }

    assert_eq!(db.places(&[c, b, a]).await, [Some(1), Some(2), Some(3)]);
    for id in [a, b, c] {
        assert_eq!(db.column(id).await, Some(Column::Next));
        assert!(!db.started(id).await, "release starts nothing");
    }
    db.drop().await;
}

#[tokio::test]
async fn f149_park_takes_a_feature_to_later_and_release_puts_it_last_again() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.other, 3).await;
    let c = db.released(db.demo, 25).await;

    roadmap::park(&db.pool, a).await.unwrap();

    assert_eq!(db.column(a).await, Some(Column::Later));
    assert_eq!(db.rank(a).await, None);
    assert_eq!(db.places(&[a, b, c]).await, [None, Some(1), Some(2)]);

    roadmap::release(&db.pool, a).await.unwrap();
    assert_eq!(db.places(&[b, c, a]).await, [Some(1), Some(2), Some(3)]);
    db.drop().await;
}

#[tokio::test]
async fn f149_place_counts_only_features_of_next() {
    let db = Db::new().await;
    let started = db.released(db.demo, 1).await;
    let shaped = db.released(db.demo, 2).await;
    let accepted = db.released(db.demo, 3).await;
    let dropped = db.released(db.demo, 4).await;
    let last = db.released(db.other, 5).await;
    db.start(started).await;
    db.set_state(shaped, "shaped").await;
    db.set_state(accepted, "accepted").await;
    db.set_state(dropped, "dropped").await;

    assert_eq!(
        db.places(&[started, shaped, accepted, dropped, last]).await,
        [None, None, None, None, Some(1)]
    );
    db.drop().await;
}

// Earlier and later.

#[tokio::test]
async fn f149_earlier_swaps_with_the_neighbour_in_next_across_repositories() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.other, 3).await;
    let c = db.released(db.demo, 25).await;

    roadmap::earlier(&db.pool, c).await.unwrap();
    assert_eq!(db.places(&[a, c, b]).await, [Some(1), Some(2), Some(3)]);

    roadmap::earlier(&db.pool, c).await.unwrap();
    assert_eq!(db.places(&[c, a, b]).await, [Some(1), Some(2), Some(3)]);
    db.drop().await;
}

#[tokio::test]
async fn f149_later_swaps_with_the_neighbour_in_next_across_repositories() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.other, 3).await;
    let c = db.released(db.demo, 25).await;

    roadmap::later(&db.pool, a).await.unwrap();
    assert_eq!(db.places(&[b, a, c]).await, [Some(1), Some(2), Some(3)]);

    roadmap::later(&db.pool, a).await.unwrap();
    assert_eq!(db.places(&[b, c, a]).await, [Some(1), Some(2), Some(3)]);
    db.drop().await;
}

#[tokio::test]
async fn f149_earlier_and_later_skip_what_is_no_longer_in_next() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let started = db.released(db.demo, 25).await;
    let dropped = db.released(db.demo, 26).await;
    let d = db.released(db.demo, 27).await;
    db.start(started).await;
    db.set_state(dropped, "dropped").await;
    let kept = [db.rank(started).await, db.rank(dropped).await];

    roadmap::earlier(&db.pool, d).await.unwrap();
    assert_eq!(db.places(&[d, a]).await, [Some(1), Some(2)]);

    roadmap::later(&db.pool, d).await.unwrap();
    assert_eq!(db.places(&[a, d]).await, [Some(1), Some(2)]);
    assert_eq!([db.rank(started).await, db.rank(dropped).await], kept);
    db.drop().await;
}

#[tokio::test]
async fn f149_earlier_on_the_first_and_later_on_the_last_change_nothing() {
    let db = Db::new().await;
    db.released(db.demo, 24).await;
    db.released(db.demo, 25).await;
    let ids: Vec<i64> = db.snapshot().await.iter().map(|r| r.0).collect();
    let before = db.snapshot().await;

    assert_no_database_error(roadmap::earlier(&db.pool, ids[0]).await);
    assert_no_database_error(roadmap::later(&db.pool, ids[1]).await);

    assert_eq!(db.snapshot().await, before);
    db.drop().await;
}

// Refusals: a started feature.

#[tokio::test]
async fn f149_park_release_and_reorder_refuse_a_started_feature() {
    let db = Db::new().await;
    db.released(db.demo, 23).await;
    let f25 = db.released(db.demo, 25).await;
    db.released(db.demo, 27).await;
    db.start(f25).await;

    // Claimed, sent back to `idea` at T1, and further on.
    for state in ["idea", "shaped", "building", "exception"] {
        db.set_state(f25, state).await;
        let before = db.snapshot().await;

        assert_has_started(roadmap::park(&db.pool, f25).await, "F25");
        assert_has_started(roadmap::release(&db.pool, f25).await, "F25");
        assert_has_started(roadmap::earlier(&db.pool, f25).await, "F25");
        assert_has_started(roadmap::later(&db.pool, f25).await, "F25");

        assert_eq!(db.snapshot().await, before, "{state}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f149_park_release_and_reorder_refuse_a_feature_that_is_not_an_idea() {
    let db = Db::new().await;
    db.released(db.demo, 23).await;
    let f25 = db.released(db.demo, 25).await;
    db.released(db.demo, 27).await;
    // In `now` by its state, without a `started_at`.
    db.set_state(f25, "shaped").await;
    let before = db.snapshot().await;

    assert_has_started(roadmap::park(&db.pool, f25).await, "F25");
    assert_has_started(roadmap::release(&db.pool, f25).await, "F25");
    assert_has_started(roadmap::earlier(&db.pool, f25).await, "F25");
    assert_has_started(roadmap::later(&db.pool, f25).await, "F25");

    assert_eq!(db.snapshot().await, before);
    db.drop().await;
}

/// Run `call` while a claim of `claimed` is written and not yet committed, then
/// commit the claim.
async fn during_a_claim<F>(db: &Db, claimed: i64, call: F) -> anyhow::Result<()>
where
    F: Future<Output = anyhow::Result<()>> + Send + 'static,
{
    let mut claim = db.pool.begin().await.unwrap();
    sqlx::query("update features set started_at = now() where id = $1")
        .bind(claimed)
        .execute(&mut *claim)
        .await
        .unwrap();
    let call = tokio::spawn(call);
    tokio::time::sleep(Duration::from_millis(500)).await;
    claim.commit().await.unwrap();
    tokio::time::timeout(Duration::from_secs(20), call)
        .await
        .expect("the call ends")
        .unwrap()
}

#[tokio::test]
async fn f149_park_refuses_against_a_concurrent_claim() {
    let db = Db::new().await;
    let f25 = db.released(db.demo, 25).await;
    let rank = db.rank(f25).await;
    let pool = db.pool.clone();

    let r = during_a_claim(&db, f25, async move { roadmap::park(&pool, f25).await }).await;

    assert_has_started(r, "F25");
    assert_eq!(db.rank(f25).await, rank, "an undone claim finds its place");
    db.drop().await;
}

#[tokio::test]
async fn f149_release_refuses_against_a_concurrent_claim() {
    let db = Db::new().await;
    let f25 = db.released(db.demo, 25).await;
    db.released(db.demo, 27).await;
    let rank = db.rank(f25).await;
    let pool = db.pool.clone();

    let r = during_a_claim(&db, f25, async move { roadmap::release(&pool, f25).await }).await;

    assert_has_started(r, "F25");
    assert_eq!(db.rank(f25).await, rank);
    db.drop().await;
}

#[tokio::test]
async fn f149_reorder_refuses_against_a_concurrent_claim() {
    for down in [false, true] {
        let db = Db::new().await;
        let a = db.released(db.demo, 23).await;
        let f25 = db.released(db.demo, 25).await;
        let c = db.released(db.demo, 27).await;
        let ranks = [db.rank(a).await, db.rank(f25).await, db.rank(c).await];
        let pool = db.pool.clone();

        let r = during_a_claim(&db, f25, async move {
            if down {
                roadmap::later(&pool, f25).await
            } else {
                roadmap::earlier(&pool, f25).await
            }
        })
        .await;

        assert_has_started(r, "F25");
        assert_eq!(
            [db.rank(a).await, db.rank(f25).await, db.rank(c).await],
            ranks
        );
        db.drop().await;
    }
}

#[tokio::test]
async fn f149_reorder_leaves_a_neighbour_that_is_claimed_at_the_same_time() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.demo, 25).await;
    let rank = db.rank(a).await;
    let pool = db.pool.clone();

    let r = during_a_claim(&db, a, async move { roadmap::earlier(&pool, b).await }).await;

    assert_no_database_error(r);
    assert_eq!(
        db.rank(a).await,
        rank,
        "the claimed feature keeps its place"
    );
    assert_eq!(db.places(&[a, b]).await, [None, Some(1)]);
    db.drop().await;
}

#[tokio::test]
async fn f149_park_and_claim_at_the_same_time_cannot_both_win() {
    let db = Db::new().await;
    for issue in 1..=20 {
        let id = db.released(db.demo, issue).await;

        let (claimed, parked) = tokio::join!(
            roadmap::claim(&db.pool, db.demo),
            roadmap::park(&db.pool, id)
        );

        match claimed.unwrap() {
            Some(got) => {
                assert_eq!(got, id);
                assert_has_started(parked, &format!("F{issue}"));
                assert!(db.started(id).await);
                assert!(db.rank(id).await.is_some());
            }
            None => {
                parked.unwrap();
                assert!(!db.started(id).await);
                assert_eq!(db.rank(id).await, None);
            }
        }
    }
    db.drop().await;
}

// Claim and its undo.

#[tokio::test]
async fn f149_claim_starts_the_first_of_next_of_one_repository() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.other, 3).await;
    let c = db.released(db.demo, 25).await;
    let d = db.released(db.other, 4).await;
    // The owner's order, not the issue number.
    roadmap::earlier(&db.pool, c).await.unwrap();
    roadmap::earlier(&db.pool, c).await.unwrap();

    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), Some(c));
    assert!(db.started(c).await);
    assert_eq!(db.column(c).await, Some(Column::Now));
    assert!(!db.started(a).await && !db.started(b).await && !db.started(d).await);

    assert_eq!(roadmap::claim(&db.pool, db.other).await.unwrap(), Some(b));
    assert_eq!(db.places(&[a, d]).await, [Some(1), Some(2)]);

    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), Some(a));
    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), None);
    assert!(!db.started(d).await);
    db.drop().await;
}

#[tokio::test]
async fn f149_claim_takes_nothing_that_is_not_in_next() {
    let db = Db::new().await;
    let parked = db.idea(db.demo, 1).await;
    let shaped = db.released(db.demo, 2).await;
    let dropped = db.released(db.demo, 3).await;
    db.set_state(shaped, "shaped").await;
    db.set_state(dropped, "dropped").await;
    let before = db.snapshot().await;

    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), None);

    assert_eq!(db.snapshot().await, before);
    assert!(!db.started(parked).await);
    db.drop().await;
}

#[tokio::test]
async fn f149_claim_does_not_start_a_feature_parked_at_the_same_time() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let mut park = db.pool.begin().await.unwrap();
    sqlx::query("update features set next_rank = null where id = $1")
        .bind(a)
        .execute(&mut *park)
        .await
        .unwrap();
    let (pool, repo) = (db.pool.clone(), db.demo);
    let claim = tokio::spawn(async move { roadmap::claim(&pool, repo).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    park.commit().await.unwrap();

    let claimed = tokio::time::timeout(Duration::from_secs(20), claim)
        .await
        .expect("the claim ends")
        .unwrap()
        .unwrap();

    assert_eq!(claimed, None);
    assert!(!db.started(a).await);
    db.drop().await;
}

#[tokio::test]
async fn f149_an_undone_claim_has_its_place_again() {
    let db = Db::new().await;
    let a = db.released(db.demo, 24).await;
    let b = db.released(db.demo, 25).await;
    let rank = db.rank(a).await;
    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), Some(a));
    assert_eq!(db.rank(a).await, rank, "a claim keeps the rank");

    roadmap::unclaim(&db.pool, a).await.unwrap();

    assert!(!db.started(a).await);
    assert_eq!(db.rank(a).await, rank);
    assert_eq!(db.column(a).await, Some(Column::Next));
    assert_eq!(db.places(&[a, b]).await, [Some(1), Some(2)]);
    assert_eq!(roadmap::claim(&db.pool, db.demo).await.unwrap(), Some(a));
    db.drop().await;
}

// Writes at the same time.

/// While another writer holds one of the two rows, a reorder has written
/// nothing that others can see and holds an advisory lock.
#[tokio::test]
async fn f149_a_reorder_is_one_transaction_under_an_advisory_lock() {
    for held in [0, 1] {
        let db = Db::new().await;
        let a = db.released(db.demo, 24).await;
        let b = db.released(db.demo, 25).await;
        let ranks = [db.rank(a).await, db.rank(b).await];
        let mut other = db.pool.begin().await.unwrap();
        sqlx::query("select id from features where id = $1 for update")
            .bind([a, b][held])
            .execute(&mut *other)
            .await
            .unwrap();

        let pool = db.pool.clone();
        let reorder = tokio::spawn(async move { roadmap::earlier(&pool, b).await });
        tokio::time::sleep(Duration::from_millis(500)).await;

        assert!(!reorder.is_finished(), "it waits for row {held}");
        assert_eq!([db.rank(a).await, db.rank(b).await], ranks, "row {held}");
        // Only this schema's connections.
        let locks: i64 = sqlx::query_scalar(
            "select count(*) from pg_locks l join pg_stat_activity s on s.pid = l.pid \
             where l.locktype = 'advisory' and l.granted and s.application_name = $1",
        )
        .bind(&db.schema.name)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(locks, 1, "row {held}");

        other.commit().await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), reorder)
            .await
            .expect("the reorder ends")
            .unwrap()
            .unwrap();
        assert_eq!(db.places(&[b, a]).await, [Some(1), Some(2)]);
        db.drop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn f149_two_reorders_never_give_two_features_one_place() {
    let db = Db::new().await;
    let mut ids = vec![];
    for issue in 1..=4 {
        ids.push(db.released(db.demo, issue).await);
    }
    let ranks = "select next_rank from features order by next_rank";
    let before: Vec<i64> = sqlx::query_scalar(ranks).fetch_all(&db.pool).await.unwrap();

    for round in 0..40 {
        let (x, y) = (ids[round % 4], ids[(round + 1 + round / 4 % 3) % 4]);
        let (p, q) = (db.pool.clone(), db.pool.clone());
        let first = tokio::spawn(async move { roadmap::earlier(&p, x).await });
        let second = tokio::spawn(async move {
            if round % 2 == 0 {
                roadmap::later(&q, y).await
            } else {
                roadmap::earlier(&q, y).await
            }
        });
        assert_no_database_error(first.await.unwrap());
        assert_no_database_error(second.await.unwrap());

        let after: Vec<i64> = sqlx::query_scalar(ranks).fetch_all(&db.pool).await.unwrap();
        assert_eq!(after, before, "round {round}: the same places, each once");
        let mut places = db.places(&ids).await;
        places.sort();
        assert_eq!(
            places,
            [Some(1), Some(2), Some(3), Some(4)],
            "round {round}"
        );
    }
    db.drop().await;
}

#[tokio::test]
async fn f149_releases_at_the_same_time_give_each_feature_a_place_of_its_own() {
    let db = Db::new().await;
    let mut ids = vec![];
    for issue in 1..=6 {
        ids.push(db.idea(db.demo, issue).await);
    }

    let calls: Vec<_> = ids
        .iter()
        .map(|&id| {
            let pool = db.pool.clone();
            tokio::spawn(async move { roadmap::release(&pool, id).await })
        })
        .collect();
    for call in calls {
        call.await.unwrap().unwrap();
    }

    let mut places = db.places(&ids).await;
    places.sort();
    assert_eq!(places, (1..=6).map(Some).collect::<Vec<_>>());
    db.drop().await;
}
