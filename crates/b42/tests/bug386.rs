//! #386: a story whose run the budget refuses holds no story slot, and the stuck-check names
//! the budget's reason.

use anyhow::Result;
use b42_bug::fakes::Fake;
use b42_bug::ports::PlanWindowHeld;
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// What `budget::judge` says of a Codex run of a step without a model.
const REASON: &str = "the step names no model, so a Codex run of it has no price";

/// The budget refuses every run of story `a`, as the story lane passes it on
/// (`PlanWindowHeld`): the story stays `ready`. Every other story stays where it is.
#[derive(Default)]
struct Unpriced {
    ticks: Mutex<Vec<String>>,
}

// `StoryStepper` is an `async_trait`, which this crate does not depend on: spelled out.
impl StoryStepper for Unpriced {
    fn tick<'a, 'b, 'f>(
        &'a self,
        _feature_id: i64,
        story_id: &'b str,
    ) -> Pin<Box<dyn Future<Output = Result<Outcome>> + Send + 'f>>
    where
        'a: 'f,
        'b: 'f,
        Self: 'f,
    {
        Box::pin(async move {
            self.ticks.lock().unwrap().push(story_id.to_owned());
            if story_id == "a" {
                return Err(PlanWindowHeld(REASON.into()).into());
            }
            Ok(Outcome::Waiting)
        })
    }
}

struct World {
    pool: PgPool,
    schema: TestSchema,
    stepper: Arc<Unpriced>,
    sched: Scheduler,
    repo: i64,
}

/// The cap is 1. Feature `demo F3` has these stories, all `ready`, in this order.
async fn world(stories: &[&str]) -> World {
    let schema = TestSchema::create("bug386").await;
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
    sqlx::query("update features set state = 'planned'")
        .execute(&pool)
        .await
        .unwrap();
    for (i, id) in stories.iter().enumerate() {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, n, title, after, paths, spec, \
             state) select id, $1, $2, $2 + 1, $1, '{}', '{src/**}', 'spec', 'ready' \
             from features",
        )
        .bind(*id)
        .bind(i as i32)
        .execute(&pool)
        .await
        .unwrap();
    }
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.config = Some("story_cap = 1\n".into());
        s.files
            .insert("docs/features/3/feature.md".into(), "# Export\n".into());
    });
    let stepper = Arc::new(Unpriced::default());
    let sched = Scheduler::new(
        pool.clone(),
        fake,
        Arc::new(FakeDesign::default()),
        stepper.clone(),
        2.0,
    );
    World {
        pool,
        schema,
        stepper,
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

    async fn drop(self) {
        drop(self.sched);
        self.pool.close().await;
        drop(self.schema);
    }
}

#[tokio::test]
async fn issue386_a_story_the_budget_refuses_holds_no_slot() {
    let w = world(&["a", "b"]).await;
    for _ in 0..3 {
        w.pass().await;
    }
    let ticks = w.stepper.ticks.lock().unwrap().clone();
    assert!(
        ticks.iter().any(|s| s == "b"),
        "story b never got the slot of the refused story a: {ticks:?}"
    );
    w.drop().await;
}

#[tokio::test]
async fn issue386_stuck_names_the_budgets_reason() {
    let w = world(&["a"]).await;
    w.pass().await;
    w.two_days_later().await;
    w.pass().await;
    b42_store::heartbeat::beat(&w.pool).await.unwrap();
    let mut conn = w.pool.acquire().await.unwrap();
    let look = b42::stuck::look(&mut conn).await.unwrap();
    drop(conn);
    let lines: Vec<String> = look.stuck.into_iter().map(|s| s.line).collect();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("demo F3.1") && l.contains(REASON)),
        "no line gives the budget's reason for story a: {lines:?}"
    );
    w.drop().await;
}
