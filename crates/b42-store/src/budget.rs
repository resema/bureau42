//! The Codex budgets (#190): prices, spend and whether a new Codex run has room.

use anyhow::Result;
use sqlx::PgConnection;

/// A model's price, in dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub cached_input: f64,
    pub output: f64,
}

impl Price {
    /// The dollars of these tokens. `uncached_input` does not include `cached_input`.
    pub fn cost(&self, uncached_input: u64, cached_input: u64, output: u64) -> f64 {
        todo!()
    }
}

/// What the budgets say of a new Codex run.
#[derive(Debug, Clone, PartialEq)]
pub enum Judgment {
    /// It has room: the price of its model and the spend expected of it.
    Start { price: Price, expected_usd: f64 },
    /// It waits, for this reason.
    Wait(String),
}

/// Judge a new Codex run of `step` with `model`, under the admission lock of the plan window,
/// which `conn`'s transaction keeps until it ends.
pub async fn judge(conn: &mut PgConnection, step: &str, model: Option<&str>) -> Result<Judgment> {
    todo!()
}
