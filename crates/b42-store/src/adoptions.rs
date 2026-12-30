//! What `b42 adopt` took, and the "left alone" Inbox item of an issue (ADR-0065).
//!
//! Every function takes the caller's connection, so it can run in the caller's transaction.
//! The item and its "told" mark are those of #183: kind `exception`, subject `issue #<n>`.

use anyhow::Result;
use sqlx::PgConnection;

/// The text of an issue the owner adopted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adoption {
    pub title: String,
    pub body: String,
    /// The newest change GitHub showed with this text, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub changed_at: String,
}

/// Store the adoption of an issue; a second one replaces the first.
pub async fn save(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    adoption: &Adoption,
) -> Result<()> {
    todo!()
}

/// The adoption of an issue, if it was adopted.
pub async fn read(conn: &mut PgConnection, repo_id: i64, issue: i32) -> Result<Option<Adoption>> {
    todo!()
}

/// Raise the "left alone" item of an issue, unless the owner was told already. Gives the id of
/// the item it raised.
pub async fn raise_left_alone(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    title: &str,
    body: &str,
) -> Result<Option<i64>> {
    todo!()
}

/// Close the open "left alone" item of an issue with the answer `adopted`, given by
/// `answered_by`.
pub async fn close_left_alone(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    answered_by: &str,
) -> Result<()> {
    todo!()
}

/// Forget that the owner was told about an issue, so that its item can be raised again.
pub async fn forget_left_alone(conn: &mut PgConnection, repo_id: i64, issue: i32) -> Result<()> {
    todo!()
}
