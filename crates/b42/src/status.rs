//! `b42 status --line`: the one line herdr shows at the right of the tab bar.
//! It runs every few seconds, so it must be quick and must never fail loudly.

use anyhow::Result;
use sqlx::PgPool;
use std::time::Duration;

/// What the line is printed when the database cannot be read.
pub const UNKNOWN: &str = "bureau42 ?";

/// How long the whole query may take before the line gives up.
const BUDGET: Duration = Duration::from_secs(2);

/// The numbers behind the line.
#[derive(Debug, PartialEq)]
pub struct Status {
    /// Inbox items without an answer.
    pub needs_you: i64,
    /// Bugs done today. Features ship only from G3 on (a planned feature is
    /// designed, not shipped).
    pub shipped_today: i64,
    /// Plan usage of the step runs of today's shipped bugs, in pu.
    pub cost_pu: f64,
    /// The daemon's heartbeat is under two passes old.
    pub daemon_fresh: bool,
}

/// The tab bar line; `bureau42 ?` on any failure. Never errors.
pub async fn line() -> String {
    match tokio::time::timeout(BUDGET, fetch()).await {
        Ok(Ok(s)) => render(&s),
        _ => UNKNOWN.to_string(),
    }
}

async fn fetch() -> Result<Status> {
    let url = std::env::var(b42_store::DATABASE_URL_ENV)?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(BUDGET)
        .connect(&url)
        .await?;
    read(&pool).await
}

/// Read the numbers.
pub async fn read(pool: &PgPool) -> Result<Status> {
    let needs_you: i64 =
        sqlx::query_scalar("select count(*) from inbox_items where answer is null")
            .fetch_one(pool)
            .await?;
    let bugs: i64 = sqlx::query_scalar(
        "select count(*) from bugs where state = 'done' and updated_at >= date_trunc('day', now())",
    )
    .fetch_one(pool)
    .await?;
    let cost_pu: f64 = sqlx::query_scalar(
        "select coalesce(sum(r.plan_usage), 0)::float8 from step_runs r
         join bugs b on b.id = r.bug_id
         where b.state = 'done' and b.updated_at >= date_trunc('day', now())",
    )
    .fetch_one(pool)
    .await?;
    let daemon_fresh = b42_store::heartbeat::read(pool)
        .await?
        .is_some_and(|h| h.fresh());
    Ok(Status {
        needs_you,
        shipped_today: bugs,
        cost_pu,
        daemon_fresh,
    })
}

/// The line: `daemon ●` while the heartbeat is fresh, `daemon ○ stale` after.
pub fn render(s: &Status) -> String {
    let daemon = if s.daemon_fresh {
        "daemon ●"
    } else {
        "daemon ○ stale"
    };
    format!(
        "{daemon} · {} need you · {} shipped {:.2} pu",
        s.needs_you, s.shipped_today, s.cost_pu
    )
}
