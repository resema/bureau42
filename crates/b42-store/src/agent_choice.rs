//! F407 (ADR-0078): the agent CLI chosen for a feature, a story or a bug. Only the choice is
//! stored here; what it means for a step is `b42_agents::Registry::route_for`.

use anyhow::{Context, Result, ensure};
use sqlx::{PgExecutor, PgPool};
use std::collections::BTreeMap;

/// The CLIs a choice can name. The checks of migration 0061 list the same.
pub const AGENTS: [&str; 3] = ["claude", "codex", "kimi"];

/// What a choice is stored on, by row id (a story by its feature's row id and its `story_id`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Feature(i64),
    Story(i64, String),
    Bug(i64),
}

/// The agent a run for `target` uses, if one is chosen: a story takes its own choice, else its
/// feature's.
pub async fn chosen<'e>(db: impl PgExecutor<'e>, target: &Target) -> Result<Option<String>> {
    let query = match target {
        Target::Feature(id) => {
            sqlx::query_scalar("select agent from features where id = $1").bind(*id)
        }
        Target::Story(feature, story) => sqlx::query_scalar(
            "select coalesce(s.agent, f.agent) from features f \
             left join stories s on s.feature_id = f.id and s.story_id = $2 where f.id = $1",
        )
        .bind(*feature)
        .bind(story),
        Target::Bug(id) => sqlx::query_scalar("select agent from bugs where id = $1").bind(*id),
    };
    let found: Option<Option<String>> = query
        .fetch_optional(db)
        .await
        .context("cannot read the chosen agent")?;
    Ok(found.flatten())
}

/// The choice stored on `target` itself, without what it inherits.
pub async fn own<'e>(db: impl PgExecutor<'e>, target: &Target) -> Result<Option<String>> {
    match target {
        Target::Story(feature, story) => {
            let found: Option<Option<String>> = sqlx::query_scalar(
                "select agent from stories where feature_id = $1 and story_id = $2",
            )
            .bind(*feature)
            .bind(story)
            .fetch_optional(db)
            .await
            .context("cannot read the chosen agent")?;
            Ok(found.flatten())
        }
        _ => chosen(db, target).await,
    }
}

/// Store the choice; `None` clears it. An error when there is no such row.
pub async fn set<'e>(db: impl PgExecutor<'e>, target: &Target, agent: Option<&str>) -> Result<()> {
    let query = match target {
        Target::Feature(id) => sqlx::query("update features set agent = $1 where id = $2")
            .bind(agent)
            .bind(*id),
        Target::Story(feature, story) => {
            sqlx::query("update stories set agent = $1 where feature_id = $2 and story_id = $3")
                .bind(agent)
                .bind(*feature)
                .bind(story)
        }
        Target::Bug(id) => sqlx::query("update bugs set agent = $1 where id = $2")
            .bind(agent)
            .bind(*id),
    };
    let rows = query
        .execute(db)
        .await
        .context("cannot store the chosen agent")?
        .rows_affected();
    ensure!(rows == 1, "there is nothing to store the agent on");
    Ok(())
}

/// Every stored choice.
pub async fn all(pool: &PgPool) -> Result<BTreeMap<Target, String>> {
    let rows: Vec<(String, i64, String, String)> = sqlx::query_as(
        "select 'feature', id, '', agent from features where agent is not null \
         union all \
         select 'story', feature_id, story_id, agent from stories where agent is not null \
         union all \
         select 'bug', id, '', agent from bugs where agent is not null",
    )
    .fetch_all(pool)
    .await
    .context("cannot read the chosen agents")?;
    Ok(rows
        .into_iter()
        .map(|(kind, id, story, agent)| {
            let target = match kind.as_str() {
                "feature" => Target::Feature(id),
                "story" => Target::Story(id, story),
                _ => Target::Bug(id),
            };
            (target, agent)
        })
        .collect())
}

/// The choice after `current` in the cycle none, claude, codex, kimi, none.
pub fn next(current: Option<&str>) -> Option<&'static str> {
    match current {
        None => Some(AGENTS[0]),
        Some(current) => AGENTS
            .iter()
            .position(|a| *a == current)
            .and_then(|i| AGENTS.get(i + 1))
            .copied(),
    }
}
