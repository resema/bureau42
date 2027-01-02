//! The bug slots of a repository (ADR-0083, arc42 05 "Bug slots"). A slot is
//! taken by a `step_runs` row that is `running` and has `bug_slot`.

use anyhow::Result;
use sqlx::PgConnection;

/// Write the cap of the repository `repo_id`.
pub async fn set_cap(conn: &mut PgConnection, repo_id: i64, cap: usize) -> Result<()> {
    sqlx::query("update repos set bug_cap = $2 where id = $1")
        .bind(repo_id)
        .bind(i64::try_from(cap)?)
        .execute(conn)
        .await?;
    Ok(())
}

/// The cap of the repository `repo_id`.
pub async fn cap(conn: &mut PgConnection, repo_id: i64) -> Result<usize> {
    let cap: i64 = sqlx::query_scalar("select bug_cap from repos where id = $1")
        .bind(repo_id)
        .fetch_one(conn)
        .await?;
    Ok(usize::try_from(cap)?)
}

/// How many slots of the repository `repo_id` are taken.
pub async fn taken(conn: &mut PgConnection, repo_id: i64) -> Result<usize> {
    let taken: i64 = sqlx::query_scalar(
        "select count(*) from step_runs r join bugs b on b.id = r.bug_id \
         where b.repo_id = $1 and r.status = 'running' and r.bug_slot",
    )
    .bind(repo_id)
    .fetch_one(conn)
    .await?;
    Ok(usize::try_from(taken)?)
}

/// Whether the repository `repo_id` has a free slot. It locks nothing: a caller
/// that takes the slot must keep others out until its run is recorded.
pub async fn free(conn: &mut PgConnection, repo_id: i64) -> Result<bool> {
    Ok(taken(&mut *conn, repo_id).await? < cap(conn, repo_id).await?)
}
