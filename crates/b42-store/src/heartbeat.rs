//! The daemon's heartbeat (U3): one row, written on every pass of the
//! daemon's reporting loop and read by the board and the status line.

use anyhow::Result;
use sqlx::PgPool;
use std::time::Duration;

/// Time between two daemon passes that write the heartbeat.
pub const PASS_EVERY: Duration = Duration::from_secs(5);

/// A heartbeat older than this many passes is stale.
pub const STALE_AFTER_PASSES: u32 = 2;

/// The last heartbeat, as the database sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Heartbeat {
    /// Seconds since the heartbeat.
    pub age_secs: f64,
    /// Time of the heartbeat, `HH:MM`.
    pub at: String,
}

/// Fresh: under two passes old. A negative age (clock step) counts as fresh.
pub fn is_fresh(age_secs: f64) -> bool {
    age_secs < PASS_EVERY.as_secs_f64() * f64::from(STALE_AFTER_PASSES)
}

impl Heartbeat {
    pub fn fresh(&self) -> bool {
        is_fresh(self.age_secs)
    }
}

/// Record a pass now; returns its time as `HH:MM`.
pub async fn beat(pool: &PgPool) -> Result<String> {
    Ok(sqlx::query_scalar(
        "insert into daemon_heartbeat (id, at) values (1, now()) \
         on conflict (id) do update set at = excluded.at \
         returning to_char(at, 'HH24:MI')",
    )
    .fetch_one(pool)
    .await?)
}

/// The last heartbeat; `None` when the daemon never ran.
pub async fn read(pool: &PgPool) -> Result<Option<Heartbeat>> {
    let row: Option<(f64, String)> = sqlx::query_as(
        "select extract(epoch from now() - at)::float8, to_char(at, 'HH24:MI') \
         from daemon_heartbeat where id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(age_secs, at)| Heartbeat { age_secs, at }))
}
