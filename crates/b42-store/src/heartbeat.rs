//! The daemon's heartbeat (U3): one row, written on every pass of the
//! daemon's reporting loop and read by the board and the status line.

use anyhow::Result;
use sqlx::PgPool;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

/// Time between two daemon passes that write the heartbeat.
pub const PASS_EVERY: Duration = Duration::from_secs(5);

/// `default`, unless `variable` holds a number of whole seconds above zero (tests set it, so
/// that they need not wait in real time).
pub fn seconds_from_env(variable: &str, default: Duration) -> Duration {
    seconds(std::env::var(variable).ok().as_deref(), default)
}

fn seconds(set: Option<&str>, default: Duration) -> Duration {
    set.and_then(|v| v.parse().ok())
        .filter(|s| *s > 0)
        .map_or(default, Duration::from_secs)
}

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

/// The host's time zone as an IANA name (`Europe/Zurich`), for showing times
/// in the owner's local time; the database runs in UTC. `$TZ` first, then the
/// target of the `/etc/localtime` link (`.../zoneinfo/<name>`); `UTC` when
/// neither gives a name. A name Postgres does not know falls back to UTC in
/// the query, so the heartbeat itself never fails on it.
pub fn local_zone() -> String {
    zone_from(
        std::env::var("TZ").ok().as_deref(),
        std::fs::read_link("/etc/localtime")
            .ok()
            .as_deref()
            .and_then(|p| p.to_str()),
    )
}

fn zone_from(tz: Option<&str>, localtime: Option<&str>) -> String {
    let named = |z: &str| {
        let z = z.trim_start_matches(':');
        (!z.is_empty()
            && z.chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c)))
        .then(|| z.to_owned())
    };
    tz.and_then(named)
        .or_else(|| {
            localtime
                .and_then(|l| l.split_once("zoneinfo/"))
                .and_then(|(_, z)| named(z))
        })
        .unwrap_or_else(|| "UTC".into())
}

/// The commit a binary at `exe` was released from: `…/releases/<sha>/<name>` (ADR-0022).
pub fn release_of(exe: &Path) -> Option<String> {
    let dir = exe.parent()?;
    (dir.parent()?.file_name()? == "releases")
        .then(|| dir.file_name()?.to_str().map(str::to_owned))?
}

/// The commit of the running binary; `None` outside a release folder (a checkout's build).
/// Read once: `current` may move while the process runs.
pub fn running_sha() -> Option<&'static str> {
    static SHA: OnceLock<Option<String>> = OnceLock::new();
    SHA.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        release_of(&std::fs::canonicalize(exe).ok()?)
    })
    .as_deref()
}

/// Record a pass now; returns its time as `HH:MM` in the host's time zone.
pub async fn beat(pool: &PgPool) -> Result<String> {
    Ok(sqlx::query_scalar(
        "insert into daemon_heartbeat (id, at, sha) values (1, now(), $2) \
         on conflict (id) do update set at = excluded.at, sha = excluded.sha \
         returning to_char(at at time zone coalesce((select name from pg_timezone_names where name = $1), 'UTC'), 'HH24:MI')",
    )
    .bind(local_zone())
    .bind(running_sha())
    .fetch_one(pool)
    .await?)
}

/// The last heartbeat; `None` when the daemon never ran.
pub async fn read(pool: &PgPool) -> Result<Option<Heartbeat>> {
    let row: Option<(f64, String)> = sqlx::query_as(
        "select extract(epoch from now() - at)::float8, \
                to_char(at at time zone coalesce((select name from pg_timezone_names where name = $1), 'UTC'), 'HH24:MI') \
         from daemon_heartbeat where id = 1",
    )
    .bind(local_zone())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(age_secs, at)| Heartbeat { age_secs, at }))
}

#[cfg(test)]
mod tests {
    use super::{PASS_EVERY, release_of, seconds, zone_from};
    use std::time::Duration;

    #[test]
    fn only_a_number_of_seconds_above_zero_replaces_a_default() {
        assert_eq!(PASS_EVERY, Duration::from_secs(5));
        for set in [None, Some(""), Some("0"), Some("-1"), Some("1.5")] {
            assert_eq!(seconds(set, PASS_EVERY), PASS_EVERY, "{set:?}");
        }
        assert_eq!(seconds(Some("1"), PASS_EVERY), Duration::from_secs(1));
    }

    #[test]
    fn sys64_a_binary_in_a_release_folder_knows_its_commit() {
        let at = |p: &str| release_of(std::path::Path::new(p));
        assert_eq!(at("/h/releases/abc123/b42d").as_deref(), Some("abc123"));
        assert_eq!(at("/src/target/release/b42d"), None);
    }

    #[test]
    fn u3_the_zone_comes_from_tz_then_localtime_then_utc() {
        assert_eq!(zone_from(Some("Europe/Zurich"), None), "Europe/Zurich");
        assert_eq!(zone_from(Some(":Asia/Tokyo"), None), "Asia/Tokyo");
        assert_eq!(
            zone_from(None, Some("/var/db/timezone/zoneinfo/Europe/Zurich")),
            "Europe/Zurich"
        );
        assert_eq!(
            zone_from(Some(""), Some("/usr/share/zoneinfo/America/New_York")),
            "America/New_York"
        );
        assert_eq!(zone_from(None, Some("/etc/whatever")), "UTC");
        assert_eq!(zone_from(Some("x'; drop table y"), None), "UTC");
        assert_eq!(zone_from(None, None), "UTC");
    }
}
