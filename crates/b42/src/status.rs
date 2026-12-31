//! `b42 status --line`: the one line herdr shows at the right of the tab bar.
//! It runs every few seconds, so it must be quick and must never fail loudly.

use anyhow::Result;
use b42_board::render::clip;
use b42_store::{pause, shipped};
use sqlx::PgPool;
use std::time::Duration;

/// What the line is printed when the database cannot be read.
pub const UNKNOWN: &str = "bureau42 ?";

/// How long the whole query may take before the line gives up.
const BUDGET: Duration = Duration::from_secs(2);

/// The most characters of a pause's note the line shows.
const NOTE_WIDTH: usize = 40;

/// What is behind the line.
#[derive(Debug)]
pub struct Status {
    /// Inbox items without an answer.
    pub needs_you: i64,
    /// Bugs done and stories shipped today.
    pub shipped_today: i64,
    /// Plan usage of the step runs of those bugs and stories, in pu.
    pub cost_pu: f64,
    /// The daemon's heartbeat is under two passes old.
    pub daemon_fresh: bool,
    /// The open pause, if bureau42 is paused.
    pub paused: Option<pause::Pause>,
}

/// The tab bar line; `bureau42 ?` on any failure. Never errors.
pub async fn line() -> String {
    match tokio::time::timeout(BUDGET, fetch()).await {
        Ok(Ok(s)) => render(&s),
        _ => UNKNOWN.to_string(),
    }
}

async fn fetch() -> Result<Status> {
    let options = b42_store::database_options()?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(BUDGET)
        .connect_with(options)
        .await?;
    read(&pool).await
}

/// Read the numbers and the open pause.
pub async fn read(pool: &PgPool) -> Result<Status> {
    let needs_you: i64 =
        sqlx::query_scalar("select count(*) from inbox_items where answer is null")
            .fetch_one(pool)
            .await?;
    let shipped_today: i64 = sqlx::query_scalar(&format!(
        "select (select count(*) from bugs b where {bug}) \
              + (select count(*) from stories t where {story})",
        bug = shipped::bug_today("b"),
        story = shipped::story_today("t"),
    ))
    .fetch_one(pool)
    .await?;
    let cost_pu = shipped::cost(pool).await?;
    let daemon_fresh = b42_store::heartbeat::read(pool)
        .await?
        .is_some_and(|h| h.fresh());
    let paused = pause::current(pool).await?;
    Ok(Status {
        needs_you,
        shipped_today,
        cost_pu,
        daemon_fresh,
        paused,
    })
}

/// The line: `daemon ●` while the heartbeat is fresh, `daemon ○ stale` after; while
/// paused, since when and why follow it.
pub fn render(s: &Status) -> String {
    let daemon = if s.daemon_fresh {
        "daemon ●"
    } else {
        "daemon ○ stale"
    };
    let paused = s.paused.as_ref().map_or_else(String::new, |p| {
        format!(
            " · paused since {}: {}",
            p.since,
            clip(p.reason(), NOTE_WIDTH)
        )
    });
    format!(
        "{daemon}{paused} · {} need you · {} shipped {:.2} pu",
        s.needs_you, s.shipped_today, s.cost_pu
    )
}
