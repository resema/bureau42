//! The pause of the owner (arc42 05 "Pause and resume").

use anyhow::Result;
use sqlx::{PgExecutor, PgPool};

/// One pause.
#[derive(Debug, Clone)]
pub struct Pause {
    /// When it began, `YYYY-MM-DD HH:MM` in the host's time zone.
    pub since: String,
    /// The login name of who paused.
    pub by: String,
    /// From where: `cli` or `board`.
    pub via: String,
    /// The note, if one was given.
    pub note: Option<String>,
}

impl Pause {
    /// The note, or `no note`.
    pub fn reason(&self) -> &str {
        todo!()
    }

    /// `bureau42 is paused since <time>: <note>`.
    pub fn text(&self) -> String {
        todo!()
    }
}

/// The open pause.
pub async fn current<'e>(db: impl PgExecutor<'e>) -> Result<Option<Pause>> {
    todo!()
}

/// Pause, or with a pause open replace its note if one is given.
pub async fn pause(pool: &PgPool, who: &str, via: &str, note: Option<&str>) -> Result<Pause> {
    todo!()
}

/// End the open pause and give it; `None` when not paused.
pub async fn resume(pool: &PgPool, who: &str, via: &str) -> Result<Option<Pause>> {
    todo!()
}
