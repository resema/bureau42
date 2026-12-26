//! The hold of a deploy (SYS-64): while the row is there, no new step run is recorded and no
//! queue entry is started. Setting it and taking new work share one lock, so work that started
//! is visible to the deploy that waits for it.

use anyhow::Result;
use sqlx::{PgConnection, PgExecutor, PgPool};

/// Take the lock until the transaction ends. It is the plan window's lock, which the
/// reservation of a step run takes already.
pub async fn lock(tx: &mut PgConnection) -> Result<()> {
    sqlx::query(
        "select pg_advisory_xact_lock(hashtextextended(current_schema() || ':plan-window', 0))",
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// The commit of the deploy that holds new work, if one does.
pub async fn held<'e>(db: impl PgExecutor<'e>) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("select sha from deploy_hold where id = 1")
            .fetch_optional(db)
            .await?,
    )
}

pub async fn set(pool: &PgPool, sha: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    lock(&mut tx).await?;
    sqlx::query(
        "insert into deploy_hold (id, sha) values (1, $1) \
         on conflict (id) do update set sha = excluded.sha, since = now()",
    )
    .bind(sha)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn lift(pool: &PgPool) -> Result<()> {
    sqlx::query("delete from deploy_hold").execute(pool).await?;
    Ok(())
}
