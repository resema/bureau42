//! Questions to the owner that a step marks in its handoff (SYS-141, arc42 08).

use crate::ports::Step;
use anyhow::Result;
use sqlx::{Postgres, Transaction};

/// The work that asked. The numbers are row ids of `bugs` and `features`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    Bug(i64),
    Feature(i64),
    Story { feature: i64, story: String },
    Acceptance(i64),
}

/// The marked questions of `## Next`, in order, without the marker.
pub fn parse(handoff: &str) -> Vec<String> {
    todo!()
}

/// Insert one item and one row per question in the caller's transaction; returns the item ids
/// in the order of the questions.
pub async fn record(
    transaction: &mut Transaction<'_, Postgres>,
    work: &Work,
    step: Step,
    branch: Option<&str>,
    path: &str,
    handoff: &str,
) -> Result<Vec<i64>> {
    todo!()
}
