#![allow(dead_code)]
//! Test helper: one private schema per test, dropped at the end.

use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct TestDb {
    pub pool: PgPool,
    admin: PgPool,
    pub schema: String,
}

pub fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

impl TestDb {
    /// A fresh, empty schema; the pool's search_path is set to it.
    pub async fn empty() -> TestDb {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let schema = format!("t_{}_{}", std::process::id(), n);
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&base_url())
            .await
            .expect("connect to test database");
        admin
            .execute(format!("create schema {schema}").as_str())
            .await
            .expect("create schema");
        let url = format!("{}?options=-csearch_path%3D{schema}", base_url());
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .expect("connect to test schema");
        TestDb {
            pool,
            admin,
            schema,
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
        self.admin
            .execute(format!("drop schema {} cascade", self.schema).as_str())
            .await
            .expect("drop schema");
    }
}
