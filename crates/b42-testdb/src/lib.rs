//! Test support: one private schema per test in the database of
//! `B42_TEST_DATABASE_URL`, dropped when the guard goes out of scope, also when the test
//! panics. A live bureau42 database is refused.

use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::sync::atomic::{AtomicU32, Ordering};

/// Environment variable naming the test database.
pub const URL_ENV: &str = "B42_TEST_DATABASE_URL";

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A current reading of the plan usage at `pct` percent, its window two hours from the reset
/// (SYS-38), so that a run can start without anything asking Claude Code. The schema must be
/// migrated.
pub async fn seed_usage_reading(pool: &PgPool, pct: f64) {
    sqlx::query(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
         values (now(), $1, now() + interval '2 hours')",
    )
    .bind(pct)
    .execute(pool)
    .await
    .unwrap();
}

/// A schema of its own; dropping the value drops it.
pub struct TestSchema {
    pub name: String,
    /// Connection URL with the search_path set to the schema.
    pub url: String,
    base: String,
}

impl TestSchema {
    /// A fresh, empty schema `t_<tag>_<pid>_<n>`. Panics when `B42_TEST_DATABASE_URL` is
    /// not set, cannot be reached or names a live database.
    pub async fn create(tag: &str) -> TestSchema {
        let base = std::env::var(URL_ENV)
            .unwrap_or_else(|_| panic!("{URL_ENV} must point at a Postgres test database"));
        let live = std::env::var("B42_DATABASE_URL").ok();
        TestSchema::create_in(&base, live.as_deref(), tag)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// `create` with both URLs given. A database is live when its URL is `live`, or when
    /// bureau42 was migrated into its `public` schema (tests only migrate private ones).
    pub async fn create_in(
        base: &str,
        live: Option<&str>,
        tag: &str,
    ) -> Result<TestSchema, String> {
        let refuse = |why: &str| {
            format!(
                "refusing to run tests in a live bureau42 database: {why}. Point {URL_ENV} at \
                 a database of its own (README.md, Develop)."
            )
        };
        if live == Some(base) {
            return Err(refuse("it is the same URL as B42_DATABASE_URL"));
        }
        let mut admin = PgConnection::connect(base)
            .await
            .map_err(|e| format!("connect to test database: {e}"))?;
        let migrated: bool = sqlx::query_scalar(
            "select to_regclass('public._sqlx_migrations') is not null \
             or to_regclass('public.repos') is not null",
        )
        .fetch_one(&mut admin)
        .await
        .map_err(|e| format!("inspect test database: {e}"))?;
        if migrated {
            return Err(refuse("its public schema holds bureau42 tables"));
        }
        let name = format!(
            "t_{tag}_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        );
        admin
            .execute(format!("create schema {name}").as_str())
            .await
            .map_err(|e| format!("create schema {name}: {e}"))?;
        let _ = admin.close().await;
        let sep = if base.contains('?') { '&' } else { '?' };
        // The application name lets the drop find this schema's connections.
        let url = format!("{base}{sep}options=-csearch_path%3D{name}&application_name={name}");
        Ok(TestSchema {
            name,
            url,
            base: base.to_owned(),
        })
    }
}

impl Drop for TestSchema {
    fn drop(&mut self) {
        let (base, name) = (self.base.clone(), self.name.clone());
        // Drop is synchronous and may run inside the test's runtime: use a thread with a
        // runtime of its own.
        let dropped = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(sqlx::Error::Io)?
                .block_on(drop_schema(&base, &name))
        })
        .join();
        let failed = !matches!(dropped, Ok(Ok(())));
        if failed {
            eprintln!("schema {} was not dropped: {dropped:?}", self.name);
            assert!(std::thread::panicking(), "drop schema {}", self.name);
        }
    }
}

async fn drop_schema(base: &str, name: &str) -> Result<(), sqlx::Error> {
    let mut admin = PgConnection::connect(base).await?;
    // A failed test can leave a transaction open, and its runtime cannot roll it back
    // while we wait here: end the schema's connections first.
    sqlx::query(
        "select pg_terminate_backend(pid) from pg_stat_activity \
         where application_name = $1 and datname = current_database()",
    )
    .bind(name)
    .execute(&mut admin)
    .await?;
    admin.execute("set lock_timeout = '30s'").await?;
    admin
        .execute(format!("drop schema if exists {name} cascade").as_str())
        .await?;
    admin.close().await
}
