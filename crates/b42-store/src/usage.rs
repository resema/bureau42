//! The plan window (SYS-38): the actual usage of the plan's five hour and seven day windows.
//! The usage guard holds new runs while either is at the limit ([`GUARD_SHARE`], or the
//! settings file's) or more (#233); the cost pane draws the same figures. What is expected of
//! runs in flight is counted against the five hour window only (`ASSUMPTION`).
//! What is already used is never estimated (owner decision, 2026-12-26).
//!
//! Every window and hold is one agent's (F230): of `step_runs` and of the readings, only the
//! rows of that agent are read, for the usage recorded, expected and in flight and for the hold
//! of a hit limit. The functions without an agent are Claude's ([`CLAUDE`]). A CLI billed per
//! token or without usage readings has no window, only the hold of a limit it reported
//! ([`limit_guard`]).
//!
//! Readings come from two places, both in `plan_usage_readings`. Claude Code reports
//! `rate_limits` to the status line of an interactive session and the runner records each change
//! ([`record_reading`]). With no recent reading (older than [`READ_ANEW_MINUTES`], or its
//! window has reset) bureau42 asks Claude Code itself (`b42_runner::plan_usage`,
//! [`record_usage`]). The cost pane shows a reading for [`READING_TTL_MINUTES`], the guard
//! starts runs on it for [`START_READING_MINUTES`] only. Both count every session on the plan, also the orchestrator and the board
//! chat. If the usage cannot be read, the reason is recorded ([`record_read_failure`]), no new
//! run starts, and the next try is a minute later at the earliest ([`read_due`]).
//!
//! The guard ([`guard`]) also counts what is in flight (Owner, 2026-12-25): a run reports its
//! usage only when it ends, so runs started together could otherwise pass the limit. Every
//! `running` Claude row of `step_runs` holds the usage expected of its step, whatever repository
//! or lane started it, and a new run starts only if the window, those and its own expected usage
//! stay under the limit. With nothing in flight the window alone decides, so that one run
//! can always start under the limit. Judging and recording the run happen in one transaction
//! under one lock.
//!
//! `ASSUMPTION`, all of it on the careful side: what is expected of a step is
//! ([`EXPECT_QUANTILE`] of its last [`EXPECT_RUNS`] runs with usage, [`FALLBACK_RUN_PU`] with
//! none); against the reading it is converted with the window size setting ([`WINDOW_PU_ENV`],
//! default [`DEFAULT_WINDOW_PU`]); a reading taken while a run is going already holds part of
//! that run's usage, which is then counted twice. A `running` row older than
//! [`IN_FLIGHT_MINUTES`] is taken as dead and holds nothing.
//!
//! Whatever the share says, a run that hit Claude's usage limit holds new runs until the reset
//! time Claude named ([`limit_hold`], #159). `ASSUMPTION`: when that time cannot be read, the
//! hold ends with the next reading taken after the run, so that the share decides again, and
//! after [`READING_TTL_MINUTES`] at the latest. No reading from before the run is valid by then,
//! so the guard still waits for a new one.

use anyhow::{Context, Result};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};

/// The id of the agent whose window the functions without an agent read.
pub const CLAUDE: &str = "claude";

/// The plan's usage window, in hours.
pub const WINDOW_HOURS: i32 = 5;

/// A reading counts for this long after it was taken (owner decision, 2026-12-24); after that
/// the usage is read anew.
pub const READING_TTL_MINUTES: i32 = 30;

/// `ASSUMPTION` (#208): a run starts only on a reading at most this old.
pub const START_READING_MINUTES: i32 = 5;

/// `ASSUMPTION` (#208): the usage is read anew when the reading is this old: a minute before it
/// can no longer start a run, so that it does not expire while a run is being prepared.
pub const READ_ANEW_MINUTES: i32 = START_READING_MINUTES - 1;

/// After a failed read the next try waits this long (owner decision, 2026-12-26).
pub const READ_RETRY_SECONDS: i32 = 60;

/// Readings older than this are deleted when a new one is recorded (owner decision, 2026-12-24).
pub const READING_KEEP_DAYS: i32 = 7;

/// Share of the window at which new runs wait (owner decision, 2026-12-24), unless the
/// settings file says otherwise ([`crate::settings`]).
pub const GUARD_SHARE: f64 = 0.85;

/// Environment variable with the window size in pu.
pub const WINDOW_PU_ENV: &str = "B42_PLAN_WINDOW_PU";

/// `ASSUMPTION`: the window holds 35 pu. From one interval (#204, 2026-12-27): runs started
/// 11:45 to 12:55 UTC used 12.22 pu while the reading rose from 4 % to 38 %, other sessions on
/// the plan included, so the window holds about 35 pu or more. [`WINDOW_PU_ENV`] replaces it.
pub const DEFAULT_WINDOW_PU: f64 = 35.0;

/// `ASSUMPTION`: the usage expected of a run of a step that has no recorded usage yet. Not
/// measured.
pub const FALLBACK_RUN_PU: f64 = 0.25;

/// `ASSUMPTION`: how many of a step's latest runs with usage its expected usage comes from.
pub const EXPECT_RUNS: i32 = 20;

/// `ASSUMPTION`: the quantile of those runs that is expected: above the median, so that most
/// runs stay under it, and not moved by one outlier.
pub const EXPECT_QUANTILE: f64 = 0.75;

/// `ASSUMPTION`: a run still `running` after this long is dead (a step's time limit is 20
/// minutes by default). A restarted daemon marks its lost runs at once.
pub const IN_FLIGHT_MINUTES: i32 = 120;

/// The window size from [`WINDOW_PU_ENV`]; [`DEFAULT_WINDOW_PU`] when unset.
/// A value that is not a positive number is an error, not a silent default.
pub fn window_pu_from_env() -> Result<f64> {
    window_pu_from(std::env::var(WINDOW_PU_ENV).ok().as_deref())
}

fn window_pu_from(v: Option<&str>) -> Result<f64> {
    match v.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(DEFAULT_WINDOW_PU),
        Some(s) => {
            let pu: f64 = s
                .parse()
                .with_context(|| format!("{WINDOW_PU_ENV}={s:?} is not a number"))?;
            anyhow::ensure!(
                pu.is_finite() && pu > 0.0,
                "{WINDOW_PU_ENV}={s:?} must be above 0"
            );
            Ok(pu)
        }
    }
}

/// Where a [`PlanWindow`]'s share comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A reading of Claude Code's figures.
    Claude,
    /// No current reading: the share is not known.
    Unread,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Claude => "claude",
            Source::Unread => "unknown",
        }
    }
}

/// One window of a reading: used share in percent and when it resets (`HH:MM`, host time zone;
/// the seven day window with its weekday, `Mon 16:00`).
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    pub pct: f64,
    pub frees_at: String,
}

/// The plan window as of now.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanWindow {
    /// The id of the agent whose window this is.
    pub agent: String,
    /// Recorded usage of the agent's step runs started in the last five hours, in pu. Not the usage
    /// of the window, and nothing is judged by it.
    pub used_pu: f64,
    /// The window size in pu, to convert the usage expected of runs.
    pub window_pu: f64,
    /// Share of the window at which new runs wait: [`GUARD_SHARE`] or the settings file's.
    pub limit: f64,
    /// When new runs start again while something holds them: the latest reset of what
    /// holds. Else when the 5 h window resets. `HH:MM` in the host's time zone, the seven day
    /// reset with its weekday.
    pub frees_at: Option<String>,
    /// When the 5 h window resets, from the reading: `HH:MM` in the host's time zone.
    pub five_hour_frees_at: Option<String>,
    pub source: Source,
    /// Used share of the 5 h window in percent, from a valid reading; `Some` exactly
    /// when `source` is `Claude`.
    pub claude_pct: Option<f64>,
    /// The seven day window of a valid reading; new runs wait at `limit` as for the 5 h
    /// window (#233).
    pub seven_day: Option<Limit>,
    /// Without a valid reading: why the last try to read the usage failed, when it did.
    pub unread: Option<String>,
    /// Set while a run that hit the agent's usage limit holds its new runs.
    pub usage_limit: Option<LimitHold>,
}

/// New runs wait because the seven day window is at the limit (#233). Shares in percent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekHold {
    pub week_pct: u32,
    /// Set when the 5 h window is at the limit too.
    pub five_hour_pct: Option<u32>,
    /// When new runs start again, as far as the readings tell.
    pub frees_at: String,
}

impl std::fmt::Display for WeekHold {
    /// Which windows hold; the caller adds `frees_at`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.five_hour_pct {
            Some(five) => write!(
                f,
                "the 5 h window is at {five} % and the 7-day window at {} %",
                self.week_pct
            ),
            None => write!(f, "the 7-day window is at {} %", self.week_pct),
        }
    }
}

/// New runs of an agent wait because one of its runs hit the usage limit (#159, F230).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitHold {
    /// The id of the agent.
    pub agent: String,
    /// When new runs start again, at the latest: `HH:MM` in the host's time zone.
    pub until: String,
    /// Whether `until` is the reset time the CLI named.
    pub reset_read: bool,
}

/// `agent` with a capital first letter, for messages ("codex" -> "Codex").
fn named(agent: &str) -> String {
    let mut chars = agent.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

impl std::fmt::Display for LimitHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = named(&self.agent);
        if self.reset_read {
            write!(
                f,
                "{name}'s usage limit was hit, new runs wait for the reset at {}",
                self.until
            )
        } else if self.agent == CLAUDE {
            write!(
                f,
                "{name}'s usage limit was hit and its reset time cannot be read, new runs wait \
                 for the next usage reading, at the latest until {}",
                self.until
            )
        } else {
            write!(
                f,
                "{name}'s usage limit was hit and its reset time cannot be read, new runs wait, \
                 at the latest until {}",
                self.until
            )
        }
    }
}

impl PlanWindow {
    /// A window with no valid reading.
    pub fn unread(used_pu: f64, window_pu: f64) -> PlanWindow {
        PlanWindow {
            agent: CLAUDE.into(),
            used_pu,
            window_pu,
            limit: GUARD_SHARE,
            frees_at: None,
            five_hour_frees_at: None,
            source: Source::Unread,
            claude_pct: None,
            seven_day: None,
            usage_limit: None,
            unread: None,
        }
    }

    /// A window with a reading of `pct` percent.
    pub fn read(used_pu: f64, window_pu: f64, pct: f64, frees_at: Option<String>) -> PlanWindow {
        PlanWindow {
            five_hour_frees_at: frees_at.clone(),
            frees_at,
            source: Source::Claude,
            claude_pct: Some(pct),
            ..PlanWindow::unread(used_pu, window_pu)
        }
    }

    /// Used share of the window, 0.0 to 1.0 and above; not a number without a reading.
    pub fn share(&self) -> f64 {
        self.claude_pct.map_or(f64::NAN, |pct| pct / 100.0)
    }

    /// True while either window read is at the limit or above (#233), or a hit usage limit
    /// holds (#159). Else it is false: the run's [`guard`] reads the usage and refuses without
    /// one.
    pub fn held(&self) -> bool {
        self.usage_limit.is_some() || self.five_hour_full() || self.full_week().is_some()
    }

    /// True when the 5 h window read is at the limit or above.
    pub fn five_hour_full(&self) -> bool {
        self.share() >= self.limit
    }

    fn full_week(&self) -> Option<&Limit> {
        self.seven_day
            .as_ref()
            .filter(|week| week.pct / 100.0 >= self.limit)
    }

    /// The hold of the seven day window, when it is at the limit or above (#233).
    pub fn week_hold(&self) -> Option<WeekHold> {
        let week = self.full_week()?;
        let other = self.five_hour_full() || self.usage_limit.is_some();
        Some(WeekHold {
            week_pct: week.pct.round() as u32,
            five_hour_pct: self
                .claude_pct
                .filter(|_| self.five_hour_full())
                .map(|pct| pct.round() as u32),
            // Alone it ends with its own reset; beside another hold, with the latest.
            frees_at: self
                .frees_at
                .clone()
                .filter(|_| other)
                .unwrap_or_else(|| week.frees_at.clone()),
        })
    }
}

/// One window as Claude Code reports it: used percentage and reset time (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawLimit {
    pub pct: f64,
    pub resets_at: i64,
}

/// What a status line call reported: when (Unix seconds, the host script's clock) and the
/// windows it carried.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub at: i64,
    pub five_hour: Option<RawLimit>,
    pub seven_day: Option<RawLimit>,
}

fn raw_limit(rate_limits: &Value, key: &str) -> Option<RawLimit> {
    let w = rate_limits.get(key)?;
    let pct = w.get("used_percentage")?.as_f64()?;
    let resets_at = w.get("resets_at")?.as_f64()?;
    (pct.is_finite() && pct >= 0.0 && resets_at.is_finite() && resets_at > 0.0).then_some(
        RawLimit {
            pct: pct.min(100.0),
            resets_at: resets_at as i64,
        },
    )
}

/// Parse the status line JSON of Claude Code (the stdin of the status line command). `None`
/// when it has no `rate_limits` or no window with both fields (API-key logins and a session
/// before its first response carry none; either window may be absent).
pub fn parse_status(status: &Value, at: i64) -> Option<Reading> {
    let rl = status.get("rate_limits")?;
    let five_hour = raw_limit(rl, "five_hour");
    let seven_day = raw_limit(rl, "seven_day");
    (five_hour.is_some() || seven_day.is_some()).then_some(Reading {
        at,
        five_hour,
        seven_day,
    })
}

/// Parse the file the status line script of a run's container writes:
/// `{"at":<epoch s>,"status":<the status line JSON>}`. `None` for anything else.
pub fn parse_reading_file(text: &str) -> Option<Reading> {
    let v: Value = serde_json::from_str(text).ok()?;
    let at = v.get("at")?.as_i64()?;
    parse_status(v.get("status")?, at)
}

/// Record a reading (a row of `plan_usage_readings`), for the run it came from: it is that
/// run's agent's; without a run, Claude's.
pub async fn record_reading(pool: &PgPool, run_id: Option<i64>, r: &Reading) -> Result<()> {
    record_reading_on(&mut *pool.acquire().await?, run_id, r).await
}

/// [`record_reading`] on a connection.
pub async fn record_reading_on(
    conn: &mut PgConnection,
    run_id: Option<i64>,
    r: &Reading,
) -> Result<()> {
    let five_hour = r.five_hour.map(|l| (l.pct, Some(l.resets_at)));
    insert_reading(conn, None, run_id, r.at, five_hour, r.seven_day).await
}

/// [`record_reading_on`] for a reading of `agent`'s usage that no run reported.
pub async fn record_reading_on_for(
    conn: &mut PgConnection,
    agent: &str,
    r: &Reading,
) -> Result<()> {
    let five_hour = r.five_hour.map(|l| (l.pct, Some(l.resets_at)));
    insert_reading(conn, Some(agent), None, r.at, five_hour, r.seven_day).await
}

/// Record a reading of a 5 h window nothing is used of yet: 0 %, with no reset time (#208).
pub async fn record_unused_reading(
    conn: &mut PgConnection,
    at: i64,
    seven_day: Option<RawLimit>,
) -> Result<()> {
    record_unused_reading_for(conn, CLAUDE, at, seven_day).await
}

/// [`record_unused_reading`] of `agent`'s window.
pub async fn record_unused_reading_for(
    conn: &mut PgConnection,
    agent: &str,
    at: i64,
    seven_day: Option<RawLimit>,
) -> Result<()> {
    insert_reading(conn, Some(agent), None, at, Some((0.0, None)), seven_day).await
}

async fn insert_reading(
    conn: &mut PgConnection,
    agent: Option<&str>,
    run_id: Option<i64>,
    at: i64,
    five_hour: Option<(f64, Option<i64>)>,
    seven_day: Option<RawLimit>,
) -> Result<()> {
    sqlx::query(
        "insert into plan_usage_readings \
             (at, five_hour_pct, five_hour_resets_at, seven_day_pct, seven_day_resets_at, run_id, \
              agent) \
         values (to_timestamp($1::float8), $2, to_timestamp($3::float8), $4, \
                 to_timestamp($5::float8), $6, \
                 coalesce($7, (select agent from step_runs where id = $6), 'claude'))",
    )
    .bind(at as f64)
    .bind(five_hour.map(|(pct, _)| pct))
    .bind(
        five_hour
            .and_then(|(_, resets_at)| resets_at)
            .map(|t| t as f64),
    )
    .bind(seven_day.map(|l| l.pct))
    .bind(seven_day.map(|l| l.resets_at as f64))
    .bind(run_id)
    .bind(agent)
    .execute(&mut *conn)
    .await
    .context("cannot record the plan usage reading")?;
    prune_on(conn).await?;
    Ok(())
}

/// Delete the readings older than [`READING_KEEP_DAYS`]; returns how many went. Runs after each
/// recorded reading.
pub async fn prune_readings(pool: &PgPool) -> Result<u64> {
    prune_on(&mut *pool.acquire().await?).await
}

async fn prune_on(conn: &mut PgConnection) -> Result<u64> {
    let done = sqlx::query(&format!(
        "delete from plan_usage_readings where at < now() - interval '{READING_KEEP_DAYS} days'"
    ))
    .execute(conn)
    .await
    .context("cannot prune the plan usage readings")?;
    Ok(done.rows_affected())
}

/// Whether the usage must be read now: there is no valid reading of the 5 h window taken in
/// the last [`READ_ANEW_MINUTES`] and the last failure is not under [`READ_RETRY_SECONDS`] old. Takes a lock that `conn`'s
/// transaction keeps until it ends: read and record in it, so that one expired reading is read
/// once.
pub async fn read_due(conn: &mut PgConnection) -> Result<bool> {
    read_due_for(conn, CLAUDE).await
}

/// [`read_due`] of `agent`'s usage, with a lock of its own.
pub async fn read_due_for(conn: &mut PgConnection, agent: &str) -> Result<bool> {
    sqlx::query(
        "select pg_advisory_xact_lock(\
             hashtextextended(current_schema() || ':plan-usage:' || $1, 0))",
    )
    .bind(agent)
    .execute(&mut *conn)
    .await
    .context("cannot lock the plan usage")?;
    if newest_valid(conn, agent, "five_hour", "HH24:MI", READ_ANEW_MINUTES)
        .await?
        .is_some()
    {
        return Ok(false);
    }
    let failed_lately: bool = sqlx::query_scalar(&format!(
        "select exists (select 1 from plan_usage_readings where read_error is not null \
             and agent = $1 \
             and at > clock_timestamp() - interval '{READ_RETRY_SECONDS} seconds')"
    ))
    .bind(agent)
    .fetch_one(conn)
    .await
    .context("cannot read the plan usage readings")?;
    Ok(!failed_lately)
}

/// Record that the usage could not be read, and why.
pub async fn record_read_failure(conn: &mut PgConnection, why: &str) -> Result<()> {
    record_read_failure_for(conn, CLAUDE, why).await
}

/// [`record_read_failure`] of `agent`'s usage.
pub async fn record_read_failure_for(
    conn: &mut PgConnection,
    agent: &str,
    why: &str,
) -> Result<()> {
    sqlx::query(
        "insert into plan_usage_readings (at, read_error, agent) \
         values (clock_timestamp(), $1, $2)",
    )
    .bind(why)
    .bind(agent)
    .execute(&mut *conn)
    .await
    .context("cannot record the failed read of the plan usage")?;
    prune_on(conn).await?;
    Ok(())
}

/// The database's clock, in Unix seconds.
pub async fn db_now(conn: &mut PgConnection) -> Result<i64> {
    sqlx::query_scalar("select floor(extract(epoch from clock_timestamp()))::bigint")
        .fetch_one(conn)
        .await
        .context("cannot read the time")
}

/// A reset time without a year, in the time zone `zone`, as Unix seconds: in the year that
/// puts it nearest to now.
pub async fn reset_epoch(
    conn: &mut PgConnection,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    zone: &str,
) -> Result<i64> {
    sqlx::query_scalar(
        "select floor(extract(epoch from t))::bigint from ( \
             select make_timestamp(extract(year from now())::int + d, $1, $2, $3, $4, 0) \
                    at time zone $5 as t \
             from generate_series(-1, 1) d) years \
         order by abs(extract(epoch from t - now())) limit 1",
    )
    .bind(month as i32)
    .bind(day as i32)
    .bind(hour as i32)
    .bind(minute as i32)
    .bind(zone)
    .fetch_one(conn)
    .await
    .with_context(|| format!("cannot use the reset time read (zone {zone})"))
}

/// The newest reading of a window that has not reset yet and is at most `max_age` minutes old:
/// its percentage and reset time, as text and in Unix seconds. An unused window (0 %) has no
/// reset time.
async fn newest_valid(
    conn: &mut PgConnection,
    agent: &str,
    window: &str,
    format: &str,
    max_age: i32,
) -> Result<Option<(f64, Option<String>, Option<i64>)>> {
    sqlx::query_as(&format!(
        "select {window}_pct, to_char({window}_resets_at \
                at time zone coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
                '{format}'), \
                floor(extract(epoch from {window}_resets_at))::bigint \
         from plan_usage_readings \
         where agent = $2 and {window}_pct is not null \
           and ({window}_resets_at > now() \
                or ({window}_resets_at is null and {window}_pct = 0)) \
           and at > now() - interval '{max_age} minutes' \
         order by at desc, id desc limit 1"
    ))
    .bind(crate::heartbeat::local_zone())
    .bind(agent)
    .fetch_optional(conn)
    .await
    .context("cannot read the plan usage readings")
}

/// The plan window as the readings have it: the share of a valid reading of the 5 h window
/// (not reset, not older than [`READING_TTL_MINUTES`]), else none. It reads nothing from
/// Claude Code.
pub async fn plan_window(pool: &PgPool, window_pu: f64) -> Result<PlanWindow> {
    plan_window_for(pool, CLAUDE, window_pu).await
}

/// [`plan_window`] of `agent`.
pub async fn plan_window_for(pool: &PgPool, agent: &str, window_pu: f64) -> Result<PlanWindow> {
    let conn = &mut *pool.acquire().await?;
    window_on(conn, agent, window_pu, READING_TTL_MINUTES).await
}

/// [`plan_window`] with readings of at most `max_age` minutes.
async fn window_on(
    conn: &mut PgConnection,
    agent: &str,
    window_pu: f64,
    max_age: i32,
) -> Result<PlanWindow> {
    let used_pu: f64 = sqlx::query_scalar(&format!(
        "select coalesce(sum(plan_usage), 0)::float8 from step_runs \
         where agent = $1 and started_at > now() - interval '{WINDOW_HOURS} hours'"
    ))
    .bind(agent)
    .fetch_one(&mut *conn)
    .await
    .context("cannot read the plan window")?;
    let mut w = PlanWindow::unread(used_pu, window_pu);
    w.agent = agent.into();
    w.limit = crate::settings::usage_limit()?.unwrap_or(GUARD_SHARE);
    // The reset times of what holds new runs: the hold ends with the latest.
    let mut holds: Vec<(i64, String)> = Vec::new();
    if let Some((pct, Some(frees_at), Some(resets_at))) =
        newest_valid(conn, agent, "seven_day", "Dy HH24:MI", max_age).await?
    {
        if pct / 100.0 >= w.limit {
            holds.push((resets_at, frees_at.clone()));
        }
        w.seven_day = Some(Limit { pct, frees_at });
    }
    if let Some((pct, frees_at, resets_at)) =
        newest_valid(conn, agent, "five_hour", "HH24:MI", max_age).await?
    {
        w.source = Source::Claude;
        w.claude_pct = Some(pct);
        w.five_hour_frees_at = frees_at.clone();
        w.frees_at = frees_at.clone();
        if w.five_hour_full() {
            holds.extend(resets_at.zip(frees_at));
        }
    } else {
        // A reading newer than the failure clears its reason.
        w.unread = sqlx::query_scalar(
            "select read_error from plan_usage_readings \
             where agent = $1 and (five_hour_pct is not null or read_error is not null) \
             order by at desc, id desc limit 1",
        )
        .bind(agent)
        .fetch_optional(&mut *conn)
        .await
        .context("cannot read the plan usage readings")?
        .flatten();
    }
    if let Some((hold, ends_at)) = limit_hold_on(conn, agent).await? {
        holds.push((ends_at, hold.until.clone()));
        w.usage_limit = Some(hold);
    }
    if let Some((_, frees_at)) = holds.into_iter().max_by_key(|(at, _)| *at) {
        w.frees_at = Some(frees_at);
    }
    Ok(w)
}

/// The hold a run that hit Claude's usage limit puts on new runs, if it still stands.
pub async fn limit_hold(pool: &PgPool) -> Result<Option<LimitHold>> {
    limit_hold_for(pool, CLAUDE).await
}

/// [`limit_hold`] of `agent`. Without a reset time read and without readings of its own, the
/// hold lasts [`READING_TTL_MINUTES`].
pub async fn limit_hold_for(pool: &PgPool, agent: &str) -> Result<Option<LimitHold>> {
    let hold = limit_hold_on(&mut *pool.acquire().await?, agent).await?;
    Ok(hold.map(|(hold, _)| hold))
}

/// [`limit_hold_for`] for the run that is about to be recorded in `conn`'s transaction: it takes
/// the plan window's lock, as [`guard`] does. The admission of a run without a plan window.
pub async fn limit_guard(conn: &mut PgConnection, agent: &str) -> Result<Option<LimitHold>> {
    lock_window(conn).await?;
    Ok(limit_hold_on(conn, agent).await?.map(|(hold, _)| hold))
}

async fn lock_window(conn: &mut PgConnection) -> Result<()> {
    sqlx::query(
        "select pg_advisory_xact_lock(hashtextextended(current_schema() || ':plan-window', 0))",
    )
    .execute(conn)
    .await
    .context("cannot lock the plan window")?;
    Ok(())
}

/// The hold and when it ends, in Unix seconds.
async fn limit_hold_on(conn: &mut PgConnection, agent: &str) -> Result<Option<(LimitHold, i64)>> {
    let row: Option<(String, bool, i64)> = sqlx::query_as(&format!(
        "select to_char(until at time zone \
                    coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
                    'HH24:MI'), reset_read, floor(extract(epoch from until))::bigint \
         from (select coalesce(r.limit_reset_at, \
                               r.ended_at + interval '{READING_TTL_MINUTES} minutes') as until, \
                      r.limit_reset_at is not null as reset_read \
               from step_runs r \
               where r.agent = $2 and r.exit_reason = 'usage-limit' \
                 and (r.limit_reset_at is not null or not exists ( \
                      select 1 from plan_usage_readings p \
                      where p.agent = r.agent and p.five_hour_pct is not null \
                        and (p.five_hour_resets_at > now() \
                             or (p.five_hour_resets_at is null and p.five_hour_pct = 0)) \
                        and p.at > r.ended_at))) held \
         where until > now() order by until desc limit 1"
    ))
    .bind(crate::heartbeat::local_zone())
    .bind(agent)
    .fetch_optional(conn)
    .await
    .context("cannot read the usage limit hold")?;
    Ok(row.map(|(until, reset_read, ends_at)| {
        let agent = agent.to_owned();
        (
            LimitHold {
                agent,
                until,
                reset_read,
            },
            ends_at,
        )
    }))
}

/// Keep the reset time a run's usage limit message named: the next `hour:minute` in `zone`. It
/// stays null, so unread, for a zone that is not known, and for a time further away than the
/// window of `window_hours` can be (it has passed already).
pub async fn record_limit_reset(
    pool: &PgPool,
    run_id: i64,
    hour: u32,
    minute: u32,
    zone: &str,
    window_hours: Option<u32>,
) -> Result<()> {
    // One hour of slack for a rounded time; without a window, any time of day.
    let max_ahead = window_hours.map_or(25, |h| h as i32 + 1);
    sqlx::query(
        "update step_runs set limit_reset_at = ( \
             select until from ( \
                 select case when today > now() then today else tomorrow end as until \
                 from (select (d + t) at time zone z.name as today, \
                              (d + 1 + t) at time zone z.name as tomorrow \
                       from pg_timezone_names z, \
                            lateral (select (now() at time zone z.name)::date as d, \
                                            make_time($3, $4, 0) as t) local \
                       where z.name = $2) days) next \
             where until <= now() + make_interval(hours => $5)) \
         where id = $1",
    )
    .bind(run_id)
    .bind(zone)
    .bind(hour as i32)
    .bind(minute as i32)
    .bind(max_ahead)
    .execute(pool)
    .await
    .context("cannot record the reset time of the usage limit")?;
    Ok(())
}

/// The plan window as a new run finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Guard {
    /// What is used already.
    pub window: PlanWindow,
    /// Share of the window expected of the runs in flight and of the new one; 0 when nothing
    /// is in flight or the limit is 100 %.
    pub reserved: f64,
}

impl Guard {
    /// True when the new run must wait (SYS-38): also when the usage is not known.
    pub fn held(&self) -> bool {
        self.window.held()
            || self.window.claude_pct.is_none()
            || self.window.share() + self.reserved >= self.window.limit
    }
}

/// Judge a new run of `step`, by a reading of at most [`START_READING_MINUTES`]. Takes the plan window lock, which `conn`'s transaction keeps
/// until it ends: record the run (`status = 'running'`) in that transaction, so no second
/// caller can take the same room.
pub async fn guard(conn: &mut PgConnection, window_pu: f64, step: &str) -> Result<Guard> {
    guard_for(conn, CLAUDE, window_pu, step).await
}

/// [`guard`] of a new run of `agent`, by its own readings, runs and expected usage.
pub async fn guard_for(
    conn: &mut PgConnection,
    agent: &str,
    window_pu: f64,
    step: &str,
) -> Result<Guard> {
    lock_window(conn).await?;
    let window = window_on(conn, agent, window_pu, START_READING_MINUTES).await?;
    let (in_flight, in_flight_pu, next_pu): (i64, f64, f64) = sqlx::query_as(&format!(
        "with expected as ( \
             select step, percentile_cont($1) within group (order by plan_usage::float8) as pu \
             from (select step, plan_usage, \
                          row_number() over (partition by step order by id desc) as n \
                   from step_runs \
                   where agent = $5 and status <> 'running' and plan_usage > 0) latest \
             where n <= $2 group by step) \
         select count(r.id), coalesce(sum(coalesce(e.pu, $3)), 0)::float8, \
                coalesce((select pu from expected where step = $4), $3)::float8 \
         from step_runs r left join expected e on e.step = r.step \
         where r.agent = $5 and r.status = 'running' \
           and r.started_at > now() - interval '{IN_FLIGHT_MINUTES} minutes'"
    ))
    .bind(EXPECT_QUANTILE)
    .bind(EXPECT_RUNS)
    .bind(FALLBACK_RUN_PU)
    .bind(step)
    .bind(agent)
    .fetch_one(&mut *conn)
    .await
    .context("cannot read the runs in flight")?;
    // At a limit of 100 % nothing is kept free for the runs in flight: the window may be used up.
    let reserved = if in_flight == 0 || window.limit >= 1.0 {
        0.0
    } else {
        (in_flight_pu + next_pu) / window_pu
    };
    Ok(Guard { window, reserved })
}

/// Local fallback for CLIs whose step output has no plan percentage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunWindow {
    pub used: i64,
    pub runs: u32,
    pub hours: u32,
    pub hit: bool,
}

impl RunWindow {
    pub fn held(self) -> bool {
        self.hit || self.used >= i64::from(self.runs)
    }
    pub fn text(self, agent: &str) -> String {
        let hit = if self.hit { " · usage limit hit" } else { "" };
        format!(
            "{agent} plan · {} of {} runs in {} h{hit}",
            self.used, self.runs, self.hours
        )
    }
}

pub async fn run_window(
    conn: &mut PgConnection,
    agent: &str,
    (runs, hours): (u32, u32),
) -> Result<RunWindow> {
    let (used, hit): (i64, bool) = sqlx::query_as(
        "with cutoff as (select clock_timestamp() - $2::float8 * interval '1 hour' as t)
         select count(*) filter (where started_at > t),
                coalesce(bool_or(exit_reason='usage-limit' and ended_at > t),false)
         from step_runs cross join cutoff where counted_plan and agent=$1
         and (started_at > t or ended_at > t)",
    )
    .bind(agent)
    .bind(f64::from(hours))
    .fetch_one(conn)
    .await?;
    Ok(RunWindow {
        used,
        runs,
        hours,
        hit,
    })
}

/// Hold the same admission lock through insertion as the percentage and money guards.
pub async fn judge_runs(
    conn: &mut PgConnection,
    agent: &str,
    limit: (u32, u32),
) -> Result<Option<String>> {
    sqlx::query(
        "select pg_advisory_xact_lock(hashtextextended(current_schema() || ':plan-window', 0))",
    )
    .execute(&mut *conn)
    .await?;
    let window = run_window(conn, agent, limit).await?;
    Ok(window
        .held()
        .then(|| format!("waiting: {}", window.text(agent))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys38_window_size_defaults_and_refuses_nonsense() {
        assert_eq!(window_pu_from(None).unwrap(), DEFAULT_WINDOW_PU);
        assert_eq!(window_pu_from(Some(" ")).unwrap(), DEFAULT_WINDOW_PU);
        assert_eq!(window_pu_from(Some("4")).unwrap(), 4.0);
        assert!(window_pu_from(Some("lots")).is_err());
        assert!(window_pu_from(Some("0")).is_err());
        assert!(window_pu_from(Some("-1")).is_err());
    }

    #[test]
    fn sys38_without_a_reading_the_guard_holds_whatever_the_runs_used() {
        let guard = |window| Guard {
            window,
            reserved: 0.0,
        };
        assert!(guard(PlanWindow::unread(0.0, 2.0)).held());
        // Far above the window in pu: the reading alone decides.
        assert!(!guard(PlanWindow::read(9.0, 2.0, 10.0, None)).held());
    }

    const FULL: &str = r#"{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":42.5,"resets_at":1766592000},"seven_day":{"used_percentage":11,"resets_at":1767000000}}}"#;

    fn status(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn real_usage_status_with_both_windows_parses() {
        let r = parse_status(&status(FULL), 7).unwrap();
        assert_eq!(r.at, 7);
        assert_eq!(
            r.five_hour,
            Some(RawLimit {
                pct: 42.5,
                resets_at: 1_766_592_000
            })
        );
        assert_eq!(r.seven_day.unwrap().pct, 11.0);
    }

    #[test]
    fn real_usage_status_without_rate_limits_is_no_reading() {
        assert_eq!(parse_status(&status(r#"{"model":{"id":"x"}}"#), 7), None);
        assert_eq!(parse_status(&status(r#"{"rate_limits":{}}"#), 7), None);
        // A window with a field missing or nonsense is dropped.
        let s = status(
            r#"{"rate_limits":{"five_hour":{"used_percentage":10},"seven_day":{"used_percentage":-1,"resets_at":5}}}"#,
        );
        assert_eq!(parse_status(&s, 7), None);
    }

    #[test]
    fn real_usage_status_with_only_seven_day_has_no_five_hour() {
        let s = status(
            r#"{"rate_limits":{"seven_day":{"used_percentage":80,"resets_at":1767000000}}}"#,
        );
        let r = parse_status(&s, 7).unwrap();
        assert_eq!(r.five_hour, None);
        assert_eq!(r.seven_day.unwrap().pct, 80.0);
    }

    #[test]
    fn real_usage_a_percentage_above_100_is_clamped() {
        let s = status(r#"{"rate_limits":{"five_hour":{"used_percentage":130,"resets_at":99}}}"#);
        assert_eq!(parse_status(&s, 1).unwrap().five_hour.unwrap().pct, 100.0);
    }

    #[test]
    fn real_usage_the_script_file_wraps_the_status_with_a_time() {
        let file = format!(r#"{{"at":1766580000,"status":{FULL}}}"#);
        let r = parse_reading_file(&file).unwrap();
        assert_eq!(r.at, 1_766_580_000);
        assert_eq!(r.five_hour.unwrap().pct, 42.5);
        assert_eq!(parse_reading_file("not json"), None);
        assert_eq!(parse_reading_file(r#"{"status":{}}"#), None);
        assert_eq!(parse_reading_file(r#"{"at":1,"status":{}}"#), None);
    }

    #[test]
    fn real_usage_a_claude_share_decides_held_at_85_percent() {
        let mut w = PlanWindow::read(0.1, 2.5, 84.9, None);
        assert!(!w.held());
        w.claude_pct = Some(85.0);
        assert!(w.held());
        assert!((w.share() - 0.85).abs() < 1e-9);
        assert_eq!(w.source.label(), "claude");
    }
}
