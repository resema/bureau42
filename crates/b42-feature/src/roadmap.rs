//! F149 (ADR-0030): the column of a feature and the owner's order.

use crate::state::State;
use anyhow::Result;
use sqlx::PgPool;

/// A column of the roadmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Done,
    Now,
    Next,
    Later,
}

/// The column of a feature; `None` is not shown. `started` is `started_at`
/// set, `ranked` is `next_rank` set.
pub fn column(_state: State, _started: bool, _ranked: bool) -> Option<Column> {
    todo!()
}

/// The place of a feature in `next`, from 1, over all repositories.
pub async fn place(_pool: &PgPool, _feature: i64) -> Result<Option<i64>> {
    todo!()
}

/// Put a feature of `later` at the end of `next`.
pub async fn release(_pool: &PgPool, _feature: i64) -> Result<()> {
    todo!()
}

/// Take a feature of `next` back to `later`.
pub async fn park(_pool: &PgPool, _feature: i64) -> Result<()> {
    todo!()
}

/// Swap a feature with the one before it in `next`.
pub async fn earlier(_pool: &PgPool, _feature: i64) -> Result<()> {
    todo!()
}

/// Swap a feature with the one after it in `next`.
pub async fn later(_pool: &PgPool, _feature: i64) -> Result<()> {
    todo!()
}

/// Start the first feature of `next` of one repository; returns its id.
pub async fn claim(_pool: &PgPool, _repo_id: i64) -> Result<Option<i64>> {
    todo!()
}

/// Undo a claim: the feature has its place in `next` again.
pub async fn unclaim(_pool: &PgPool, _feature: i64) -> Result<()> {
    todo!()
}
