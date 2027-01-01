//! F407 (ADR-0078): `b42 feature agent`, `b42 bug agent` and `--agent`, over the rows that
//! keep the choice.

use crate::refuse;
use anyhow::Result;
use b42_feature::{names, roadmap};
use b42_store::agent_choice::{self, Target};
use sqlx::PgPool;

/// The word that clears a choice.
pub const NONE: &str = "none";

/// `54` or `F54` is a feature, `54.2` or `F54.2` its story 2.
pub fn parse_work(text: &str) -> Result<(i32, Option<i32>), String> {
    let (feature, story) = match text.trim().split_once('.') {
        Some((feature, story)) => (feature, Some(story)),
        None => (text, None),
    };
    let wrong = || format!("{text:?} is not a feature or a story (54, F54, 54.2 or F54.2)");
    let issue = names::parse_feature(feature).map_err(|_| wrong())?;
    let story = story.map(|n| n.parse().map_err(|_| wrong())).transpose()?;
    Ok((issue, story))
}

/// `none` is no choice.
pub fn choice(word: &str) -> Option<&str> {
    Some(word).filter(|w| *w != NONE)
}

fn said(name: &str, agent: Option<&str>) -> String {
    match agent {
        Some(agent) => format!("agent: {name} runs on {agent}"),
        None => format!("agent: {name} has no own choice"),
    }
}

/// Choose the agent of a feature or, with `story`, of its story with that number; returns what
/// to tell the owner.
pub async fn set_feature(
    pool: &PgPool,
    issue: i32,
    story: Option<i32>,
    repo: Option<&str>,
    agent: Option<&str>,
) -> Result<String> {
    let id = b42_board::db::resolve_feature(pool, issue, repo).await?;
    let (target, name) = match story {
        None => (Target::Feature(id), names::feature(issue)),
        Some(n) => {
            let found: Option<String> = sqlx::query_scalar(
                "select story_id from stories \
                 where feature_id = $1 and coalesce(n, position + 1) = $2",
            )
            .bind(id)
            .bind(n)
            .fetch_optional(pool)
            .await?;
            let Some(slug) = found else {
                return refuse(format!("{} has no story {n}", names::feature(issue)));
            };
            let name = names::story(issue, n, &slug);
            (Target::Story(id, slug), name)
        }
    };
    agent_choice::set(pool, &target, agent).await?;
    Ok(said(&name, agent))
}

/// Choose the agent of the bug with issue number `issue` of `repo` (its name or `owner/name`).
pub async fn set_bug(
    pool: &PgPool,
    issue: i32,
    repo: Option<&str>,
    agent: Option<&str>,
) -> Result<String> {
    let found: Vec<(i64, String)> = sqlx::query_as(
        "select b.id, r.name from bugs b join repos r on r.id = b.repo_id \
         where b.issue_number = $1 and ($2::text is null or r.name = $2 or r.github = $2) \
         order by r.name",
    )
    .bind(issue)
    .bind(repo)
    .fetch_all(pool)
    .await?;
    match found.as_slice() {
        [] => refuse(format!("no recorded bug #{issue}")),
        [(id, name)] => {
            agent_choice::set(pool, &Target::Bug(*id), agent).await?;
            Ok(said(&format!("bug {name}#{issue}"), agent))
        }
        _ => refuse(format!(
            "several repositories have a bug #{issue}: pass --repo"
        )),
    }
}

/// `b42 feature release <n> --agent`: the choice is stored first, so that no run of the
/// released feature starts on another agent; a refused release takes it back.
pub async fn release_on(pool: &PgPool, feature: i64, agent: &str) -> Result<()> {
    let target = Target::Feature(feature);
    let before = agent_choice::own(pool, &target).await?;
    agent_choice::set(pool, &target, Some(agent)).await?;
    if let Err(e) = roadmap::release(pool, feature).await {
        agent_choice::set(pool, &target, before.as_deref()).await?;
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f407_a_feature_and_a_story_are_told_apart() {
        assert_eq!(parse_work("54"), Ok((54, None)));
        assert_eq!(parse_work("F54"), Ok((54, None)));
        assert_eq!(parse_work("54.2"), Ok((54, Some(2))));
        assert_eq!(parse_work("F54.2"), Ok((54, Some(2))));
        for text in ["", "54.", "54.x", "x", "54.2.1"] {
            assert!(parse_work(text).is_err(), "{text:?}");
        }
        assert_eq!(choice("none"), None);
        assert_eq!(choice("kimi"), Some("kimi"));
    }
}
