//! #259: a `queued` story with queue input waits for a story slot while the cap is full. The
//! daemon says so once per wait, and the stuck-check lists the story after a limit.

use anyhow::Result;
use b42_bug::fakes::Fake;
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// A stepper whose stories stay where they are.
struct Stays;

// `StoryStepper` is an `async_trait`, which this crate does not depend on: spelled out.
impl StoryStepper for Stays {
    fn tick<'a, 'b, 'f>(
        &'a self,
        _feature_id: i64,
        _story_id: &'b str,
    ) -> Pin<Box<dyn Future<Output = Result<Outcome>> + Send + 'f>>
    where
        'a: 'f,
        'b: 'f,
        Self: 'f,
    {
        Box::pin(async { Ok(Outcome::Waiting) })
    }
}

struct World {
    pool: PgPool,
    schema: TestSchema,
    sched: Scheduler,
    repo: i64,
}

/// The cap is 1. Story `a` (`demo F3.1`) is `testing` and has the slot; story `b`
/// (`demo F3.2`) is `queued`, its merge-queue entry failed, and Resolve has its input.
async fn world() -> World {
    let schema = TestSchema::create("bug259").await;
    let pool = b42_store::connect(&schema.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'o/demo') returning id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    store::insert_new(&pool, repo, 3, "Export", "body")
        .await
        .unwrap();
    sqlx::raw_sql(
        "update features set state = 'planned';
         insert into stories (feature_id, story_id, position, n, title, after, paths, spec, state)
             select id, 'a', 0, 1, 'a', '{}', '{src/**}', 'spec', 'testing' from features;
         insert into stories (feature_id, story_id, position, n, title, after, paths, spec, state,
                              pr_number, input)
             select id, 'b', 1, 2, 'b', '{}', '{src/**}', 'spec', 'queued', 228,
                    'The merge queue ended Failed: conflict with main' from features;
         insert into queue_entries (repo_id, pr_number, branch, state)
             select id, 228, 'b', 'failed' from repos;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.config = Some("story_cap = 1\n".into());
        s.files
            .insert("docs/features/3/feature.md".into(), "# Export\n".into());
    });
    let sched = Scheduler::new(
        pool.clone(),
        fake,
        Arc::new(FakeDesign::default()),
        Arc::new(Stays),
        2.0,
    );
    World {
        pool,
        schema,
        sched,
        repo,
    }
}

impl World {
    async fn pass(&self) {
        self.sched.run_repo(self.repo).await.unwrap();
        self.sched.idle().await;
    }

    /// Everything the database says happened, happened two days earlier.
    async fn two_days_later(&self) {
        let columns: Vec<(String, String)> = sqlx::query_as(
            "select table_name::text, column_name::text from information_schema.columns \
             where table_schema = current_schema() and data_type = 'timestamp with time zone' \
             and table_name <> '_sqlx_migrations'",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        for (table, column) in columns {
            sqlx::query(&format!(
                "update \"{table}\" set \"{column}\" = \"{column}\" - interval '2 days'"
            ))
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }

    /// The references the stuck-check lists, with a daemon that is alive.
    async fn stuck(&self) -> Vec<String> {
        b42_store::heartbeat::beat(&self.pool).await.unwrap();
        let mut conn = self.pool.acquire().await.unwrap();
        let look = b42::stuck::look(&mut conn).await.unwrap();
        look.stuck.into_iter().map(|s| s.reference).collect()
    }

    async fn drop(self) {
        drop(self.sched);
        self.pool.close().await;
        drop(self.schema);
    }
}

/// The log is the process's stderr, so the test runs itself again as a child and reads the
/// child's.
#[tokio::test]
async fn issue259_a_wait_for_a_slot_is_logged_once() {
    const NAME: &str = "issue259_a_wait_for_a_slot_is_logged_once";
    const CHILD: &str = "B42_TEST_ISSUE259_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let w = world().await;
        for _ in 0..3 {
            w.pass().await;
        }
        w.drop().await;
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([NAME, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{log}");
    let lines: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("b42d: story ") && l.contains("/b: ") && l.contains("slot"))
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "one line for one wait of story b over three passes: {log:?}"
    );
}

#[tokio::test]
async fn issue259_a_long_wait_for_a_slot_is_stuck() {
    let w = world().await;
    w.pass().await;
    let young = w.stuck().await;
    assert!(young.is_empty(), "a wait that just began: {young:?}");
    w.two_days_later().await;
    w.pass().await;
    let old = w.stuck().await;
    assert!(
        old.iter().any(|r| r == "demo F3.2"),
        "story b has waited two days for a slot: {old:?}"
    );
    w.drop().await;
}
