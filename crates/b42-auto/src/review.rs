//! The lists of decisions, keep and undo requests (F179 story `review`).

use crate::classify::Case;
use anyhow::Result;
use sqlx::PgPool;

/// What the owner did with a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    Kept,
    Undone,
}

/// One recorded decision, as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub number: i64,
    /// The question, as copied into the record.
    pub asked: String,
    pub answer: String,
    pub why: String,
    /// What it would take to undo it, in words.
    pub undo: String,
    /// `None` until the owner keeps or undoes it.
    pub review: Option<Review>,
    /// False for a deploy and a `deny`, which offer only keep.
    pub offers_undo: bool,
}

/// The text a record holds in `item_case` for this case.
pub fn case_name(case: Case) -> &'static str {
    todo!()
}

/// The critical decisions neither kept nor undone, of every period, oldest first.
pub async fn critical_list(db: &PgPool) -> Result<Vec<Decision>> {
    todo!()
}

/// Every recorded decision, oldest first.
pub async fn all_decisions(db: &PgPool) -> Result<Vec<Decision>> {
    todo!()
}

/// Mark the decision as the owner's.
pub async fn keep(db: &PgPool, number: i64) -> Result<()> {
    todo!()
}

/// Record the request to undo the decision.
pub async fn undo(db: &PgPool, number: i64) -> Result<()> {
    todo!()
}

/// Remember that the list was opened now.
pub async fn list_opened(db: &PgPool) -> Result<()> {
    todo!()
}
