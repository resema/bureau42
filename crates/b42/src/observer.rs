//! One pass of the observer (SYS-78, SYS-79, ADR-0023): the pane lines, and its own items.

use anyhow::Result;
use b42_inbox::Notifier;
use sqlx::postgres::PgConnectOptions;

/// What the pane was told at the last pass.
#[derive(Debug, Default)]
pub struct Memory {}

/// Connect as `connect` says (it may block), look once, raise and close the observer's items
/// and return the pane lines, without newlines: what became stuck, what cleared, then the sign
/// of life.
pub async fn pass<C>(connect: C, memory: &mut Memory, notifier: &dyn Notifier) -> Vec<String>
where
    C: FnOnce() -> Result<PgConnectOptions> + Send + 'static,
{
    todo!()
}
