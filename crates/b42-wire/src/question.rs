//! The withdrawal pass of the questions (arc42 06 "Work that is dropped").

use anyhow::Result;
use b42_bug::ports::IssueForge;
use sqlx::PgPool;

/// One pass over every repository: close the open question items of work that is dropped or
/// done, or whose issue is closed, with the answer `cleared`.
pub async fn withdraw(_pool: &PgPool, _forge: &dyn IssueForge) -> Result<()> {
    todo!()
}
