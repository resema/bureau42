//! Which database bureau42 talks to (SYS-67). `B42_DATABASE_URL` wins; without it the
//! password comes from the Keychain and is never part of a URL, an argument or a variable.

use crate::connections::named;
use crate::{DATABASE_URL_ENV, keychain};
use anyhow::{Context, Result, anyhow};
use sqlx::postgres::PgConnectOptions;

/// The Keychain item holding the password of the database.
pub const KEYCHAIN_ITEM: &str = "bureau42-db-password";
/// Another item name, for tests and trials.
pub const KEYCHAIN_ITEM_ENV: &str = "B42_DB_KEYCHAIN_ITEM";
/// Another port than the one of compose.yaml.
pub const PORT_ENV: &str = "B42_DB_PORT";
const PORT: u16 = 5442;

/// The Keychain item name in use.
pub fn keychain_item() -> String {
    std::env::var(KEYCHAIN_ITEM_ENV)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| KEYCHAIN_ITEM.to_owned())
}

/// The compose database with `password`. 127.0.0.1, not `localhost`: the port is published
/// there only.
pub fn local_options(password: &str) -> Result<PgConnectOptions> {
    let port = match std::env::var(PORT_ENV) {
        Ok(p) => p
            .parse()
            .with_context(|| format!("{PORT_ENV} is not a port: {p}"))?,
        Err(_) => PORT,
    };
    Ok(named(
        PgConnectOptions::new_without_pgpass()
            .host("127.0.0.1")
            .port(port)
            .username("postgres")
            .database("postgres")
            .password(password),
    ))
}

/// The database from the environment, else the local one with the Keychain's password.
pub fn database_options() -> Result<PgConnectOptions> {
    if let Ok(url) = std::env::var(DATABASE_URL_ENV) {
        return url
            .parse()
            .map(named)
            .with_context(|| format!("{DATABASE_URL_ENV} is not a database URL"));
    }
    let item = keychain_item();
    let password = keychain::read(&item)
        // Not on a Mac: there is no `security`.
        .with_context(|| format!("{DATABASE_URL_ENV} is not set"))?
        .ok_or_else(|| {
            anyhow!("{DATABASE_URL_ENV} is not set and Keychain item {item} is missing or empty")
        })?;
    local_options(&password)
}
