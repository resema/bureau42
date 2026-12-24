//! Runs a restarted daemon lost: headless runs were its child processes, interactive containers
//! are orphaned. Their `step_runs` rows still say `running` and would stay so for ever.

use crate::runtime::{ContainerRuntime, container_name};
use anyhow::Result;
use sqlx::PgPool;

/// Mark every run still `running` as `failed` with exit reason `lost` and remove its container
/// (if any). Call once when the daemon starts, before it starts runs of its own. Returns the
/// ids. A container that cannot be removed does not stop the others.
pub async fn mark_lost_runs<R: ContainerRuntime>(pool: &PgPool, runtime: &R) -> Result<Vec<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "update step_runs set status = 'failed', exit_reason = 'lost', ended_at = now() \
         where status = 'running' returning id",
    )
    .fetch_all(pool)
    .await?;
    for id in &ids {
        if let Err(e) = runtime.remove_container(&container_name(*id)).await {
            eprintln!("b42d: cannot remove the container of lost run {id}: {e:#}");
        }
    }
    Ok(ids)
}
