//! Postgres access for bureau42: connection and embedded migrations.

pub mod heartbeat;
pub mod refs;
pub mod usage;

use anyhow::{Context, Result};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

/// Environment variable holding the Postgres connection URL.
pub const DATABASE_URL_ENV: &str = "B42_DATABASE_URL";

/// The migrations embedded at build time.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connect to the database named by `B42_DATABASE_URL`.
pub async fn connect_from_env() -> Result<PgPool> {
    let url = std::env::var(DATABASE_URL_ENV)
        .with_context(|| format!("{DATABASE_URL_ENV} is not set"))?;
    connect(&url).await
}

/// Connect to the database at `url`.
pub async fn connect(url: &str) -> Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(url)
        .await
        .context("cannot reach the database")
}

/// Apply all pending migrations. Safe to call repeatedly.
pub async fn migrate(pool: &PgPool) -> Result<()> {
    MIGRATOR.run(pool).await.context("migration failed")
}
