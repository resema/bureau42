//! F149 (ADR-0030): the column of a feature and the owner's order.
//!
//! `next` holds the ideas that have a rank and no `started_at`. Park, release
//! and reorder lock the row before they look at it, so a claim that runs at the
//! same time is seen. Claim and reorder also take one advisory lock, so each
//! sees the order as the one before it left it.

use crate::state::State;
use anyhow::{Result, bail};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};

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
pub fn column(state: State, started: bool, ranked: bool) -> Option<Column> {
    match state {
        State::Dropped => None,
        State::Accepted => Some(Column::Done),
        _ if started || state != State::Idea => Some(Column::Now),
        _ if ranked => Some(Column::Next),
        _ => Some(Column::Later),
    }
}

/// [`column`]'s `next`, as a condition on `features`.
const IN_NEXT: &str = "state = 'idea' and started_at is null and next_rank is not null";

/// The place of a feature in `next`, from 1, over all repositories.
pub async fn place(pool: &PgPool, feature: i64) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(&format!(
        "select place from (select id, row_number() over (order by next_rank) as place \
         from features where {IN_NEXT}) n where id = $1"
    ))
    .bind(feature)
    .fetch_optional(pool)
    .await?)
}

/// Lock a feature that has not started and return its issue number and rank. A
/// started or dropped one is refused.
async fn lock_unstarted(tx: &mut PgConnection, feature: i64) -> Result<(i32, Option<i64>)> {
    let row: Option<(String, i32, String, bool, Option<i64>)> = sqlx::query_as(
        "select r.name, f.issue_number, f.state, f.started_at is not null, f.next_rank \
         from features f join repos r on r.id = f.repo_id where f.id = $1 for update of f",
    )
    .bind(feature)
    .fetch_optional(tx)
    .await?;
    let Some((repo, issue, state, started, rank)) = row else {
        bail!("no feature {feature}");
    };
    match column(State::parse(&state)?, started, rank.is_some()) {
        Some(Column::Next | Column::Later) => Ok((issue, rank)),
        Some(Column::Now | Column::Done) => bail!("{repo} F{issue} has started"),
        None => bail!("{repo} F{issue} is dropped"),
    }
}

/// Put a feature of `later` at the end of `next`.
pub async fn release(pool: &PgPool, feature: i64) -> Result<()> {
    let mut tx = pool.begin().await?;
    if lock_unstarted(&mut tx, feature).await?.1.is_none() {
        sqlx::query(
            "update features set next_rank = nextval('features_next_rank_seq') where id = $1",
        )
        .bind(feature)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Take a feature of `next` back to `later`.
pub async fn park(pool: &PgPool, feature: i64) -> Result<()> {
    let mut tx = pool.begin().await?;
    lock_unstarted(&mut tx, feature).await?;
    sqlx::query("update features set next_rank = null where id = $1")
        .bind(feature)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// A transaction under the advisory lock of the order.
async fn lock_order(pool: &PgPool) -> Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "select pg_advisory_xact_lock(hashtextextended(current_schema() || ':roadmap', 0))",
    )
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}

/// Swap a feature with its neighbour in `next`: `side` and `order` say which.
/// Without a neighbour (the feature is already at that `end`), or out of
/// `next`, it is refused and nothing changes.
async fn swap(pool: &PgPool, feature: i64, side: &str, order: &str, end: &str) -> Result<()> {
    let mut tx = lock_order(pool).await?;
    let (issue, rank) = lock_unstarted(&mut tx, feature).await?;
    let Some(rank) = rank else {
        bail!("F{issue} is in later: only features in next have an order");
    };
    let neighbour: Option<(i64, i64)> = sqlx::query_as(&format!(
        "select id, next_rank from features where {IN_NEXT} and next_rank {side} $1 \
         order by next_rank {order} limit 1 for update"
    ))
    .bind(rank)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((other, other_rank)) = neighbour else {
        bail!("F{issue} is already {end} in next");
    };
    for (id, new_rank) in [(feature, other_rank), (other, rank)] {
        sqlx::query("update features set next_rank = $2 where id = $1")
            .bind(id)
            .bind(new_rank)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Swap a feature with the one before it in `next`.
pub async fn earlier(pool: &PgPool, feature: i64) -> Result<()> {
    swap(pool, feature, "<", "desc", "first").await
}

/// Swap a feature with the one after it in `next`.
pub async fn later(pool: &PgPool, feature: i64) -> Result<()> {
    swap(pool, feature, ">", "asc", "last").await
}

/// Start the first feature of `next` of one repository; returns its id.
pub async fn claim(pool: &PgPool, repo_id: i64) -> Result<Option<i64>> {
    let mut tx = lock_order(pool).await?;
    // `for update` checks the condition again after a wait, so a feature parked
    // meanwhile is passed over.
    let claimed = sqlx::query_scalar(&format!(
        "update features set started_at = now() where id = \
         (select id from features where repo_id = $1 and {IN_NEXT} \
          order by next_rank limit 1 for update) returning id"
    ))
    .bind(repo_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(claimed)
}

/// Undo a claim: the feature has its place in `next` again.
pub async fn unclaim(pool: &PgPool, feature: i64) -> Result<()> {
    sqlx::query("update features set started_at = null where id = $1")
        .bind(feature)
        .execute(pool)
        .await?;
    Ok(())
}
