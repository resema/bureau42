#![allow(dead_code)]
//! Test helper: one private schema per test, dropped at the end.

use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};

pub struct TestDb {
    pub pool: PgPool,
    pub schema: String,
    guard: TestSchema,
}

impl TestDb {
    /// A fresh, empty schema; the pool's search_path is set to it.
    pub async fn empty() -> TestDb {
        let guard = TestSchema::create("feature").await;
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&guard.url)
            .await
            .expect("connect to test schema");
        TestDb {
            pool,
            schema: guard.name.clone(),
            guard,
        }
    }

    /// A fresh schema with all migrations applied.
    pub async fn migrated() -> TestDb {
        let db = TestDb::empty().await;
        b42_store::migrate(&db.pool).await.expect("migrate");
        db
    }

    pub async fn exec(&self, sql: &str) -> Result<(), sqlx::Error> {
        sqlx::query(sql).execute(&self.pool).await.map(|_| ())
    }

    pub async fn drop(self) {
        self.pool.close().await;
        drop(self.guard);
    }
}
