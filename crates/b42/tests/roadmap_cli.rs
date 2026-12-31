//! Feature #149, story planning-commands (SYS-84, SYS-86): `b42 feature
//! earlier|later|park|release` and the column in `b42 feature list`.

use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::process::{Command, Output};

/// A migrated schema with the repositories `demo` and `other`.
struct Db {
    pool: PgPool,
    schema: TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = TestSchema::create("roadmap_cli").await;
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        sqlx::query(
            "insert into repos (name, github) values ('demo', 'o/demo'), ('other', 'o/other')",
        )
        .execute(&pool)
        .await
        .unwrap();
        Db { pool, schema }
    }

    /// Record an `idea` of `repo`, in `later`; its title is `t<issue>`.
    async fn idea(&self, repo: &str, issue: i32) -> i64 {
        sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title) \
             select id, $2, 't' || $2::text from repos where name = $1 returning id",
        )
        .bind(repo)
        .bind(issue)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// An `idea` at the end of `next`.
    async fn released(&self, repo: &str, issue: i32) -> i64 {
        let id = self.idea(repo, issue).await;
        self.rank_last(id).await;
        id
    }

    async fn rank_last(&self, id: i64) {
        sqlx::query(
            "update features set next_rank = nextval('features_next_rank_seq') where id = $1",
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn set_state(&self, id: i64, state: &str) {
        sqlx::query("update features set state = $2 where id = $1")
            .bind(id)
            .bind(state)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn start(&self, id: i64) {
        sqlx::query("update features set started_at = now() where id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// What a refused command must leave alone.
    async fn snapshot(&self) -> Vec<(i64, String, Option<i64>, Option<String>)> {
        sqlx::query_as("select id, state, next_rank, started_at::text from features order by id")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    fn b42(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(args)
            .env("B42_DATABASE_URL", &self.schema.url)
            // Never the owner's Keychain item: it opens the live database.
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .output()
            .unwrap()
    }

    /// Run a command that must succeed.
    fn ok(&self, args: &[&str]) {
        let o = self.b42(args);
        assert!(o.status.success(), "{args:?}: {o:?}");
    }

    /// The command fails, says why and writes nothing.
    async fn refused(&self, args: &[&str], why: &str) {
        let before = self.snapshot().await;
        let o = self.b42(args);
        assert!(!o.status.success(), "{args:?}: {o:?}");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains(why),
            "{args:?}: {o:?}"
        );
        assert_eq!(self.snapshot().await, before, "{args:?}");
    }

    /// Reference and column of every line of `b42 feature list`, in its order.
    fn columns(&self) -> Vec<(String, String)> {
        let o = self.b42(&["feature", "list"]);
        assert!(o.status.success(), "{o:?}");
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                assert_eq!(f.len(), 5, "{line:?}");
                (f[1].to_owned(), f[4].to_owned())
            })
            .collect()
    }
}

fn lines(want: &[(&str, &str)]) -> Vec<(String, String)> {
    want.iter()
        .map(|(r, c)| ((*r).to_owned(), (*c).to_owned()))
        .collect()
}

/// `demo F24`, `other F3` and `demo F25` in `next`, in this order.
async fn three_in_next() -> Db {
    let db = Db::new().await;
    db.released("demo", 24).await;
    db.released("other", 3).await;
    db.released("demo", 25).await;
    db
}

#[tokio::test]
async fn f149_b42_feature_release_puts_a_feature_at_the_end_of_next() {
    let db = Db::new().await;
    db.idea("demo", 24).await;
    db.idea("demo", 25).await;

    db.ok(&["feature", "release", "F25"]);
    db.ok(&["feature", "release", "24"]);

    assert_eq!(
        db.columns(),
        lines(&[("demo F25", "next 1"), ("demo F24", "next 2")])
    );
}

#[tokio::test]
async fn f149_b42_feature_park_takes_a_feature_of_next_to_later() {
    let db = three_in_next().await;

    db.ok(&["feature", "park", "F24"]);

    assert_eq!(
        db.columns(),
        lines(&[
            ("other F3", "next 1"),
            ("demo F25", "next 2"),
            ("demo F24", "later"),
        ])
    );
}

#[tokio::test]
async fn f149_b42_feature_earlier_swaps_with_the_one_before_in_next() {
    let db = three_in_next().await;

    db.ok(&["feature", "earlier", "F25"]);

    assert_eq!(
        db.columns(),
        lines(&[
            ("demo F24", "next 1"),
            ("demo F25", "next 2"),
            ("other F3", "next 3"),
        ])
    );
}

#[tokio::test]
async fn f149_b42_feature_later_swaps_with_the_one_after_in_next() {
    let db = three_in_next().await;

    db.ok(&["feature", "later", "F24"]);

    assert_eq!(
        db.columns(),
        lines(&[
            ("other F3", "next 1"),
            ("demo F24", "next 2"),
            ("demo F25", "next 3"),
        ])
    );
}

#[tokio::test]
async fn bug378_b42_feature_earlier_on_the_first_and_later_on_the_last_say_so() {
    let db = three_in_next().await;

    db.refused(
        &["feature", "earlier", "F24"],
        "F24 is already first in next",
    )
    .await;
    db.refused(&["feature", "later", "F25"], "F25 is already last in next")
        .await;
}

#[tokio::test]
async fn f149_demo_the_chat_plans_earlier_shows_f25_before_f24_in_next() {
    let db = Db::new().await;
    db.released("demo", 24).await;
    db.released("demo", 25).await;

    db.ok(&["feature", "earlier", "F25"]);

    assert_eq!(
        db.columns(),
        lines(&[("demo F25", "next 1"), ("demo F24", "next 2")])
    );
}

#[tokio::test]
async fn f149_b42_feature_planning_commands_take_the_repo_of_a_shared_number() {
    let db = Db::new().await;
    db.idea("demo", 3).await;
    db.idea("other", 3).await;

    for verb in ["release", "park", "earlier", "later"] {
        db.refused(&["feature", verb, "F3"], "pass --repo").await;
    }

    db.ok(&["feature", "release", "F3", "--repo", "o/other"]);
    db.ok(&["feature", "release", "F3", "--repo", "demo"]);
    assert_eq!(
        db.columns(),
        lines(&[("other F3", "next 1"), ("demo F3", "next 2")])
    );

    db.ok(&["feature", "earlier", "F3", "--repo", "demo"]);
    assert_eq!(
        db.columns(),
        lines(&[("demo F3", "next 1"), ("other F3", "next 2")])
    );

    db.ok(&["feature", "later", "F3", "--repo", "demo"]);
    assert_eq!(
        db.columns(),
        lines(&[("other F3", "next 1"), ("demo F3", "next 2")])
    );

    db.ok(&["feature", "park", "F3", "--repo", "o/other"]);
    assert_eq!(
        db.columns(),
        lines(&[("demo F3", "next 1"), ("other F3", "later")])
    );
}

#[tokio::test]
async fn f149_b42_feature_planning_commands_refuse_a_started_feature() {
    let db = Db::new().await;
    db.released("demo", 23).await;
    let f25 = db.released("demo", 25).await;
    db.released("demo", 27).await;
    db.start(f25).await;

    for verb in ["release", "park", "earlier", "later"] {
        db.refused(&["feature", verb, "F25"], "demo F25 has started")
            .await;
    }
}

#[tokio::test]
async fn f149_b42_feature_planning_commands_refuse_a_dropped_feature() {
    let db = Db::new().await;
    let f25 = db.released("demo", 25).await;
    db.set_state(f25, "dropped").await;

    for verb in ["release", "park", "earlier", "later"] {
        db.refused(&["feature", verb, "F25"], "demo F25 is dropped")
            .await;
    }
}

#[tokio::test]
async fn f149_b42_feature_planning_commands_refuse_an_unknown_feature() {
    let db = three_in_next().await;

    for verb in ["release", "park", "earlier", "later"] {
        db.refused(&["feature", verb, "F99"], "no feature with issue number 99")
            .await;
    }
}

#[tokio::test]
async fn f149_b42_feature_list_groups_done_now_next_later_dropped() {
    let db = Db::new().await;
    // Recorded in an order that is none of the list's.
    let dropped = db.idea("demo", 1).await;
    db.idea("demo", 2).await;
    let next_second = db.idea("demo", 3).await;
    let started = db.idea("demo", 4).await;
    let done = db.idea("demo", 5).await;
    let next_first = db.idea("other", 6).await;
    let shaped = db.idea("demo", 7).await;
    db.idea("other", 8).await;
    let done_too = db.idea("other", 9).await;
    let dropped_too = db.idea("other", 10).await;

    db.set_state(dropped, "dropped").await;
    db.set_state(dropped_too, "dropped").await;
    db.set_state(done, "accepted").await;
    db.set_state(done_too, "accepted").await;
    db.set_state(shaped, "shaped").await;
    db.start(started).await;
    db.rank_last(next_first).await;
    db.rank_last(next_second).await;

    assert_eq!(
        db.columns(),
        lines(&[
            ("demo F5", "done"),
            ("other F9", "done"),
            ("demo F4", "now"),
            ("demo F7", "now"),
            ("other F6", "next 1"),
            ("demo F3", "next 2"),
            ("demo F2", "later"),
            ("other F8", "later"),
            ("demo F1", "-"),
            ("other F10", "-"),
        ])
    );
}
