//! On, off, the end; the one rule for "is it on".
//!
//! There is one switch for all repositories: the single row of `auto_mode`. The async functions
//! take any executor, so that a caller can ask inside its own transaction.

use anyhow::{Context, Result, bail};
use sqlx::{PgExecutor, PgPool};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Runtime;

/// The one rule for "is it on": before the end and not switched off, by the database's clock.
/// `statement_timestamp()` also moves on inside a long transaction, unlike `now()`.
macro_rules! is_on_sql {
    () => {
        "auto_mode.switched_off_at is null and statement_timestamp() < auto_mode.ends_at"
    };
}

/// The period of auto mode that was switched on last.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub on_since: SystemTime,
    pub ends_at: SystemTime,
    pub period: i64,
}

/// Switch on for `lasting` from now. Refused without it. While on, the period stays and only the
/// end moves.
pub async fn on(db: impl PgExecutor<'_>, lasting: Option<Duration>) -> Result<()> {
    let Some(lasting) = lasting.filter(|d| !d.is_zero()) else {
        bail!("auto mode needs a time to stay on for");
    };
    sqlx::query(concat!(
        "insert into auto_mode (period, on_since, ends_at)
         values (1, statement_timestamp(), statement_timestamp() + make_interval(secs => $1))
         on conflict (id) do update set
             period = case when ",
        is_on_sql!(),
        " then auto_mode.period else auto_mode.period + 1 end,
             on_since = case when ",
        is_on_sql!(),
        " then auto_mode.on_since else excluded.on_since end,
             ends_at = excluded.ends_at,
             switched_off_at = null"
    ))
    .bind(lasting.as_secs_f64())
    .execute(db)
    .await
    .context("cannot switch auto mode on")?;
    Ok(())
}

/// Switch off. Does nothing when auto mode is not on, so a period that ran out stays one.
pub async fn off(db: impl PgExecutor<'_>) -> Result<()> {
    sqlx::query(concat!(
        "update auto_mode set switched_off_at = statement_timestamp() where ",
        is_on_sql!()
    ))
    .execute(db)
    .await
    .context("cannot switch auto mode off")?;
    Ok(())
}

/// Before the end and not switched off, by the database's clock.
pub async fn is_on(db: impl PgExecutor<'_>) -> Result<bool> {
    sqlx::query_scalar(concat!(
        "select exists (select 1 from auto_mode where ",
        is_on_sql!(),
        ")"
    ))
    .fetch_one(db)
    .await
    .context("cannot read whether auto mode is on")
}

/// `None` when auto mode was never switched on. After off or the end it is the last period.
pub async fn state(db: impl PgExecutor<'_>) -> Result<Option<State>> {
    // Microseconds since 1970, which is what a timestamptz holds.
    let row: Option<(i64, i64, i64)> = sqlx::query_as(
        "select (extract(epoch from on_since) * 1000000)::bigint,
                (extract(epoch from ends_at) * 1000000)::bigint,
                period
         from auto_mode",
    )
    .fetch_optional(db)
    .await
    .context("cannot read the state of auto mode")?;
    let time = |micros: i64| UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs());
    Ok(row.map(|(on_since, ends_at, period)| State {
        on_since: time(on_since),
        ends_at: time(ends_at),
        period,
    }))
}

/// A blocking handle on the one switch in the database, for callers without a runtime. It must
/// not be used from inside one.
pub struct Switch {
    runtime: Runtime,
    pool: PgPool,
}

impl Switch {
    /// Connect to the database at `url`, which is migrated already.
    pub fn open(url: &str) -> Result<Switch, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("cannot start a runtime: {e}"))?;
        let pool = runtime.block_on(b42_store::connect(url)).map_err(text)?;
        Ok(Switch { runtime, pool })
    }

    /// Switch on for `lasting` from now. Refused without it.
    pub fn on(&self, lasting: Option<Duration>) -> Result<(), String> {
        self.runtime.block_on(on(&self.pool, lasting)).map_err(text)
    }

    pub fn off(&self) -> Result<(), String> {
        self.runtime.block_on(off(&self.pool)).map_err(text)
    }

    /// Before the end and not switched off, by the database's clock.
    pub fn is_on(&self) -> Result<bool, String> {
        self.runtime.block_on(is_on(&self.pool)).map_err(text)
    }

    /// `None` when auto mode was never switched on.
    pub fn state(&self) -> Result<Option<State>, String> {
        self.runtime.block_on(state(&self.pool)).map_err(text)
    }
}

fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}
