//! Postgres access for bureau42: connection and embedded migrations.

pub mod adoptions;
pub mod budget;
pub mod database;
pub mod dependants;
pub mod first;
pub mod heartbeat;
pub mod hold;
pub mod keychain;
pub mod pause;
pub mod refs;
pub mod rotate;
pub mod settings;
pub mod shipped;
pub mod unsaved;
pub mod usage;

use anyhow::{Context, Result};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

pub use database::database_options;

/// Environment variable holding the Postgres connection URL.
pub const DATABASE_URL_ENV: &str = "B42_DATABASE_URL";

/// The migrations embedded at build time.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connect to the database of `database_options`.
pub async fn connect_from_env() -> Result<PgPool> {
    connect_with(database_options()?).await
}

/// Connect to the database at `url`.
pub async fn connect(url: &str) -> Result<PgPool> {
    pool_options()
        .connect(url)
        .await
        .context("cannot reach the database")
}

pub async fn connect_with(options: PgConnectOptions) -> Result<PgPool> {
    pool_options()
        .connect_with(options)
        .await
        .context("cannot reach the database")
}

fn pool_options() -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
}

/// Apply all pending migrations. Safe to call repeatedly.
pub async fn migrate(pool: &PgPool) -> Result<()> {
    MIGRATOR.run(pool).await.context("migration failed")
}

#[cfg(test)]
mod tests {
    use super::MIGRATOR;
    use std::collections::BTreeMap;

    /// Bug #265: two files with one number break every database that migrates.
    #[test]
    fn bug265_every_migration_has_its_own_number() {
        let mut seen = BTreeMap::new();
        for m in MIGRATOR
            .migrations
            .iter()
            .filter(|m| !m.migration_type.is_down_migration())
        {
            if let Some(other) = seen.insert(m.version, &m.description) {
                panic!(
                    "two migrations with number {}: `{other}` and `{}`",
                    m.version, m.description
                );
            }
        }
    }
}
