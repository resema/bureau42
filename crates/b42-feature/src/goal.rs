//! Goals (G4 Q4, Q5; SYS-50, SYS-51): a named outcome with a demo sentence, a tag on features.
//! A goal is addressed by its number; the name is a label (owner, 2026-12-25).
//! A feature has at most one goal. Regrouping is moving the tag; no pull request, nothing in git.
//! Closing and reopening a goal is the goal pass (B4), not here.

use anyhow::{Result, bail};
use serde::Serialize;
use sqlx::PgPool;

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Goal {
    pub id: i64,
    pub name: String,
    pub demo: String,
    pub state: String,
    pub features: i64,
}

fn trimmed<'a>(what: &str, s: &'a str) -> Result<&'a str> {
    let s = s.trim();
    if s.is_empty() {
        bail!("the goal {what} is empty");
    }
    Ok(s)
}

async fn check_goal(pool: &PgPool, goal: i64) -> Result<()> {
    let found: Option<i64> = sqlx::query_scalar("select id from goals where id = $1")
        .bind(goal)
        .fetch_optional(pool)
        .await?;
    found
        .map(|_| ())
        .ok_or_else(|| anyhow::anyhow!("no goal {goal}"))
}

/// Create an open goal; returns its id. A name already taken is an error (and draws no id, as
/// `store::insert_new`).
pub async fn create(pool: &PgPool, name: &str, demo: &str) -> Result<i64> {
    let (name, demo) = (trimmed("name", name)?, trimmed("demo sentence", demo)?);
    let id = sqlx::query_scalar(
        "insert into goals (name, demo) select $1, $2 \
         where not exists (select 1 from goals where name = $1) \
         on conflict (name) do nothing returning id",
    )
    .bind(name)
    .bind(demo)
    .fetch_optional(pool)
    .await?;
    id.ok_or_else(|| anyhow::anyhow!("a goal named {name:?} exists"))
}

/// Give a feature without a goal its goal. A feature that has one is refused: use [`move_to`].
/// A dropped feature is refused: it has no goal (owner, 2026-12-25; `store::save` clears the link
/// when a feature is dropped, and the column check keeps it clear).
pub async fn add(pool: &PgPool, goal: i64, feature: i64) -> Result<()> {
    check_goal(pool, goal).await?;
    let r = sqlx::query(
        "update features set goal_id = $1, updated_at = now() \
         where id = $2 and goal_id is null and state <> 'dropped'",
    )
    .bind(goal)
    .bind(feature)
    .execute(pool)
    .await?;
    if r.rows_affected() == 1 {
        return Ok(());
    }
    refusal(pool, feature, "add").await
}

/// Move a feature that has a goal to another goal.
pub async fn move_to(pool: &PgPool, goal: i64, feature: i64) -> Result<()> {
    check_goal(pool, goal).await?;
    let r = sqlx::query(
        "update features set goal_id = $1, updated_at = now() \
         where id = $2 and goal_id is not null and goal_id <> $1 and state <> 'dropped'",
    )
    .bind(goal)
    .bind(feature)
    .execute(pool)
    .await?;
    if r.rows_affected() == 1 {
        return Ok(());
    }
    refusal(pool, feature, "move").await
}

/// Why an `add` or `move` changed no row.
async fn refusal(pool: &PgPool, feature: i64, verb: &str) -> Result<()> {
    let row: Option<(String, Option<i64>)> =
        sqlx::query_as("select state, goal_id from features where id = $1")
            .bind(feature)
            .fetch_optional(pool)
            .await?;
    match row {
        None => bail!("no feature {feature}"),
        Some((s, _)) if s == "dropped" => bail!("feature {feature} is dropped; it has no goal"),
        Some((_, Some(g))) if verb == "add" => {
            bail!("feature {feature} is already in goal {g}; use `goal move`")
        }
        Some((_, None)) => bail!("feature {feature} has no goal; use `goal add`"),
        Some((_, Some(g))) => bail!("feature {feature} is already in goal {g}"),
    }
}

pub async fn rename(pool: &PgPool, goal: i64, new: &str) -> Result<()> {
    let new = trimmed("name", new)?;
    check_goal(pool, goal).await?;
    let r = sqlx::query("update goals set name = $2 where id = $1 and name <> $2")
        .bind(goal)
        .bind(new)
        .execute(pool)
        .await;
    match r {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            bail!("a goal named {new:?} exists")
        }
        Err(e) => Err(e.into()),
    }
}

pub async fn list(pool: &PgPool) -> Result<Vec<Goal>> {
    Ok(sqlx::query_as(
        "select g.id, g.name, g.demo, g.state, \
         (select count(*) from features f where f.goal_id = g.id) as features \
         from goals g order by g.id",
    )
    .fetch_all(pool)
    .await?)
}
