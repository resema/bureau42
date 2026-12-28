//! A chosen bug first (F188, ADR-0043): the one bug put first, when it holds and
//! what it waits for (arc42 05 "A chosen bug first").

use anyhow::Result;
use sqlx::{PgExecutor, PgPool};

/// The chosen bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct First {
    pub bug_id: i64,
    /// The name of its repository.
    pub repo: String,
    /// Its issue number.
    pub issue: i32,
}

/// What the chosen bug waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// A deploy's hold.
    Deploy,
    /// A hit usage limit; `until` is its end, `HH:MM`.
    UsageLimit { until: String },
    /// No current reading, and why the usage cannot be read.
    UsageUnreadable { why: String },
    /// No current reading and no recorded read error.
    UsageUnknown,
    /// The plan window; `frees_at` only when the window alone is at the limit.
    PlanWindow { frees_at: Option<String> },
    /// CI, while the bug is `reproducing`.
    Ci,
    /// The running step of another bug of its repository.
    OtherBug,
    /// The window cannot be judged.
    Unjudged { error: String },
}

impl std::fmt::Display for Wait {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// Put the bug with issue number `issue` first, or refuse and say why.
pub async fn choose(_pool: &PgPool, _issue: i32, _repo: Option<&str>) -> Result<First> {
    todo!()
}

/// The choice, if there is one.
pub async fn read<'e>(_db: impl PgExecutor<'e>) -> Result<Option<First>> {
    todo!()
}

/// Delete the choice.
pub async fn delete<'e>(_db: impl PgExecutor<'e>) -> Result<()> {
    todo!()
}

/// Whether there is a choice and it holds other runs.
pub async fn holds<'e>(_db: impl PgExecutor<'e>) -> Result<bool> {
    todo!()
}

/// What the chosen bug waits for; `None`: nothing.
pub async fn waits_for(_pool: &PgPool, _window_pu: f64) -> Result<Option<Wait>> {
    todo!()
}
