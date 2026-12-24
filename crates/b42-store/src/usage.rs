//! The plan window (SYS-38): the plan usage of the step runs that started in
//! the last five hours, against the size of the window. The usage guard holds
//! new runs while the window is at [`GUARD_SHARE`] or more; the cost pane
//! draws the same figures.
//!
//! `ASSUMPTION`: no code reads the plan's real limit, so the window size is a
//! setting ([`WINDOW_PU_ENV`], default [`DEFAULT_WINDOW_PU`]). Sessions outside
//! bureau42 (the orchestrator, the board chat) use the same plan and are not
//! counted here.

use anyhow::{Context, Result};
use sqlx::PgPool;

/// The plan's usage window, in hours.
pub const WINDOW_HOURS: i32 = 5;

/// Share of the window at which new runs wait (owner decision, 2026-12-24).
pub const GUARD_SHARE: f64 = 0.85;

/// Environment variable with the window size in pu.
pub const WINDOW_PU_ENV: &str = "B42_PLAN_WINDOW_PU";

/// `ASSUMPTION`: the window holds 2.5 pu. Not measured; the cost drawing of
/// 2026-12-24 shows 0.95 pu as 38 %.
pub const DEFAULT_WINDOW_PU: f64 = 2.5;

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

/// The plan window as of now.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanWindow {
    /// Plan usage of the step runs started in the window, in pu. A run in
    /// flight counts once it has ended (its usage is written at the end).
    pub used_pu: f64,
    /// The window size in pu.
    pub window_pu: f64,
    /// When the oldest run in the window leaves it, `HH:MM` in the host's
    /// time zone; `None` when no run is in the window.
    pub frees_at: Option<String>,
}

impl PlanWindow {
    /// Used share of the window, 0.0 to 1.0 and above.
    pub fn share(&self) -> f64 {
        self.used_pu / self.window_pu
    }

    /// True while new runs must wait (SYS-38).
    pub fn held(&self) -> bool {
        self.share() >= GUARD_SHARE
    }
}

/// Read the plan window with a window of `window_pu`.
pub async fn plan_window(pool: &PgPool, window_pu: f64) -> Result<PlanWindow> {
    let (used_pu, frees_at): (f64, Option<String>) = sqlx::query_as(&format!(
        "select coalesce(sum(plan_usage), 0)::float8, \
                to_char((min(started_at) + interval '{WINDOW_HOURS} hours') \
                        at time zone coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
                        'HH24:MI') \
         from step_runs where started_at > now() - interval '{WINDOW_HOURS} hours'"
    ))
    .bind(crate::heartbeat::local_zone())
    .fetch_one(pool)
    .await
    .context("cannot read the plan window")?;
    Ok(PlanWindow {
        used_pu,
        window_pu,
        frees_at,
    })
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
    fn sys38_held_from_85_percent() {
        let w = |used_pu| PlanWindow {
            used_pu,
            window_pu: 2.0,
            frees_at: None,
        };
        assert!(!w(1.69).held());
        assert!(w(1.7).held());
        assert!(w(2.5).held());
    }
}
