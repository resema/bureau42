//! The bug slots of a repository (ADR-0083, arc42 05 "Bug slots"). A slot is
//! taken by a `step_runs` row that is `running` and has `bug_slot`.

use anyhow::Result;
use sqlx::PgConnection;

/// Write the cap of the repository `repo_id`.
pub async fn set_cap(conn: &mut PgConnection, repo_id: i64, cap: usize) -> Result<()> {
    todo!()
}

/// The cap of the repository `repo_id`.
pub async fn cap(conn: &mut PgConnection, repo_id: i64) -> Result<usize> {
    todo!()
}

/// How many slots of the repository `repo_id` are taken.
pub async fn taken(conn: &mut PgConnection, repo_id: i64) -> Result<usize> {
    todo!()
}

/// Whether the repository `repo_id` has a free slot.
pub async fn free(conn: &mut PgConnection, repo_id: i64) -> Result<bool> {
    todo!()
}
