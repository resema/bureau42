//! The look for what is stuck (SYS-70 to SYS-76, ADR-0023): the rules, the limits and the
//! lines of `b42 stuck`. The observer uses the same look.

use anyhow::Result;
use sqlx::PgConnection;

/// What kind of thing is stuck, in the order the kinds are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Daemon,
    Item,
    Step,
    Queue,
}

/// One stuck thing.
#[derive(Debug, Clone)]
pub struct Stuck {
    pub kind: Kind,
    /// `daemon`, `item <id>`, `run <id>` or `queue <id>`.
    pub key: String,
    /// The SYS-60 reference; `daemon` for the daemon.
    pub reference: String,
    /// The line as printed, without a newline.
    pub line: String,
    /// The database's text of the `timestamptz`, exact, so that `$1::timestamptz` gives it
    /// back; `None` for `no heartbeat yet`.
    pub since: Option<String>,
    /// Whether it waits for an open Inbox item.
    pub waits: bool,
}

/// The result of one look.
#[derive(Debug, Clone)]
pub struct Look {
    /// The database's time of the look, as its text of a `timestamptz`.
    pub at: String,
    /// Daemon, Inbox items, steps, queue entries, each oldest first.
    pub stuck: Vec<Stuck>,
    /// Whether a deploy excuses the daemon.
    pub deploy_excuses: bool,
}

/// Look once, in one read only transaction. Writes nothing and runs no migration.
pub async fn look(_conn: &mut PgConnection) -> Result<Look> {
    todo!()
}
