//! One instance of bureau42 and what a deploy does to it (arc42 05 "A target"): stop,
//! start, heartbeat, dump and restore. What differs between instances is data.

use anyhow::Result;
use sqlx::postgres::PgConnectOptions;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The environment of the release's `b42`. Docker commands keep the deploy's own.
#[derive(Debug, Clone)]
pub enum Environment {
    /// The deploy's, plus these.
    Deploy(Vec<(String, String)>),
    /// Empty, plus these and nothing else.
    Only(Vec<(String, String)>),
}

#[derive(Debug, Clone)]
pub struct Target {
    pub home: PathBuf,
    pub env: Environment,
    pub database: PgConnectOptions,
    /// Where `pg_dump` and `pg_restore` run.
    pub container: String,
    /// The path of the dump.
    pub dump: PathBuf,
    /// Commands write their output here.
    pub log: PathBuf,
    /// When it passes, commands are killed and database calls end.
    pub deadline: Option<Instant>,
}

impl Target {
    /// `<release>/b42 down`, then wait until the daemon is gone.
    pub async fn stop(&self, release: &Path) -> Result<()> {
        todo!()
    }

    /// `<release>/b42 up`.
    pub async fn start(&self, release: &Path) -> Result<()> {
        todo!()
    }

    /// The database's time, as text.
    pub async fn now(&self) -> Result<String> {
        todo!()
    }

    /// Wait up to `limit` for a heartbeat of `sha` written after `since`.
    pub async fn await_beat(
        &self,
        sha: &str,
        since: &str,
        limit: Duration,
        poll: Duration,
    ) -> Result<()> {
        todo!()
    }

    /// `pg_dump` of the database `db` into `self.dump`.
    pub async fn dump(&self, db: &str) -> Result<()> {
        todo!()
    }

    /// A new database `name` with `self.dump` in it.
    pub async fn restore(&self, name: &str) -> Result<()> {
        todo!()
    }
}
