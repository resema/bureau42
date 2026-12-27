//! The mark of a lane between a step run and the save of its result (SYS-64). A run is recorded
//! as ended before the lane has stored what it made: a deploy that stopped the daemon in between
//! would make the new one run the step again. The mark is a shared advisory lock on a connection
//! of its own, so that the deploy, another process, sees it, and a daemon that dies leaves none.

use anyhow::{Context, Result};
use sqlx::{Connection, PgConnection, PgPool};
use std::cell::RefCell;
use std::future::Future;

const KEY: &str = "hashtextextended(current_schema() || ':unsaved-step', 0)";

tokio::task_local! {
    static MARK: RefCell<Option<PgConnection>>;
}

/// Run one tick of a lane, which saves its result before it returns. A mark it takes is
/// released then.
pub async fn until_saved<T>(tick: impl Future<Output = Result<T>>) -> Result<T> {
    MARK.scope(RefCell::new(None), async {
        let result = tick.await;
        if let Some(mut conn) = MARK.with(RefCell::take) {
            // Unlock first, so that the mark is gone when this returns. A connection that
            // fails here is closed or dropped, which releases the lock too.
            let _ = sqlx::query(&format!("select pg_advisory_unlock_shared({KEY})"))
                .execute(&mut conn)
                .await;
            let _ = conn.close().await;
        }
        result
    })
    .await
}

/// Mark the tick of [`until_saved`] that calls this. Call it before a step run.
pub async fn mark(pool: &PgPool) -> Result<()> {
    let marked = MARK
        .try_with(|m| m.borrow().is_some())
        .context("a step is run outside a lane's tick")?;
    if marked {
        return Ok(());
    }
    // Out of the pool: a step is long, and the pool is small.
    let mut conn = pool.acquire().await?.detach();
    sqlx::query(&format!("select pg_advisory_lock_shared({KEY})"))
        .execute(&mut conn)
        .await?;
    MARK.with(|m| *m.borrow_mut() = Some(conn));
    Ok(())
}

/// Whether any lane, of any process, is marked.
pub async fn any(pool: &PgPool) -> Result<bool> {
    // The exclusive lock is given back at once: the statement is its own transaction.
    Ok(
        sqlx::query_scalar(&format!("select not pg_try_advisory_xact_lock({KEY})"))
            .fetch_one(pool)
            .await?,
    )
}
