//! The plan's real usage from an interactive run (owner, 2026-12-24).
//!
//! The adapter's status line script keeps the CLI's own report of the plan's usage in a file in
//! the run's mounted home (`AgentCli::plan_reading_file`); the runner polls that file while the
//! run lives and records every change in `plan_usage_readings` (`b42_store::usage`). The guard
//! and the cost pane read the table. Parsing happens on the host.

use anyhow::Result;
use b42_store::usage::{Reading, parse_reading_file, record_reading};
use sqlx::PgPool;
use std::path::{Path, PathBuf};

/// Watches one run's rate limit file and records a reading when its values change.
pub struct RateLimitWatch {
    run_id: i64,
    path: PathBuf,
    last: Option<Reading>,
}

impl RateLimitWatch {
    pub fn new(run_id: i64, home_dir: &Path, file_rel: &str) -> RateLimitWatch {
        RateLimitWatch {
            run_id,
            path: home_dir.join(file_rel),
            last: None,
        }
    }

    /// Read the file; record the reading when its percentages or reset times differ from the
    /// last one recorded (the script rewrites the file on every status line update). A missing
    /// or unreadable file, or one without `rate_limits`, is no reading and no error.
    pub async fn poll(&mut self, pool: &PgPool) -> Result<()> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Ok(());
        };
        let Some(r) = parse_reading_file(&text) else {
            return Ok(());
        };
        let same = self
            .last
            .is_some_and(|l| l.five_hour == r.five_hour && l.seven_day == r.seven_day);
        if !same {
            record_reading(pool, Some(self.run_id), &r).await?;
            self.last = Some(r);
        }
        Ok(())
    }
}
