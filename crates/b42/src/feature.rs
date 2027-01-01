//! `b42 feature "<text>"` (SYS-16): open a GitHub issue labelled `feature`.

use crate::forge::{Forge, NewIssue};
use anyhow::{Context, Result};
use b42_feature::{milestone, names, store};
use b42_store::agent_choice::{self, Target};
use sqlx::PgPool;

pub const FEATURE_LABEL: &str = "feature";

/// Longest issue title; the rest of a long first line goes to the body.
const TITLE_MAX: usize = 100;

/// Split the text into an issue title (its first line, shortened) and body
/// (the whole text when the title is not all of it).
pub fn title_and_body(text: &str) -> (String, String) {
    let text = text.trim();
    let first = text.lines().next().unwrap_or("").trim();
    let title: String = first.chars().take(TITLE_MAX).collect();
    let body = if title == text { "" } else { text };
    (title, body.to_owned())
}

/// Open the issue; `repo` is `owner/name`.
pub fn open(forge: &dyn Forge, repo: &str, text: &str) -> Result<NewIssue> {
    let (title, body) = title_and_body(text);
    if title.is_empty() {
        return crate::refuse("the feature text is empty");
    }
    forge.ensure_label(repo, FEATURE_LABEL)?;
    forge.create_issue(repo, &title, &body, FEATURE_LABEL)
}

/// File a new idea, for `b42 feature "<text>"` and the pane's `i`. With a
/// milestone (and the database to write it in), the feature is recorded and put
/// into that milestone too.
pub async fn new_idea(
    forge: &dyn Forge,
    repo: &str,
    text: &str,
    milestone: Option<(&PgPool, i64)>,
) -> Result<NewIssue> {
    let Some((pool, milestone)) = milestone else {
        return open(forge, repo, text);
    };
    recorded(forge, repo, text, pool, Some(milestone), None).await
}

/// File a new idea and record it at once, with its milestone and the agent chosen for it
/// (F407), if given.
pub async fn recorded(
    forge: &dyn Forge,
    repo: &str,
    text: &str,
    pool: &PgPool,
    milestone: Option<i64>,
    agent: Option<&str>,
) -> Result<NewIssue> {
    // Everything that can refuse is asked before the issue exists.
    if let Some(milestone) = milestone
        && !milestone::list(pool)
            .await?
            .iter()
            .any(|m| m.id == milestone)
    {
        return crate::refuse(format!("no milestone {}", names::milestone(milestone)));
    }
    let repo_id: Option<i64> = sqlx::query_scalar("select id from repos where github = $1")
        .bind(repo)
        .fetch_optional(pool)
        .await?;
    let Some(repo_id) = repo_id else {
        return crate::refuse(format!("{repo} is not a registered repository"));
    };
    let issue = open(forge, repo, text)?;
    record(pool, repo_id, &issue, text, milestone, agent)
        .await
        .with_context(|| {
            let n = issue.number;
            let (mut lost, mut then) = (Vec::new(), Vec::new());
            if let Some(agent) = agent {
                lost.push("its agent");
                then.push(format!("`b42 feature agent {n} {agent} --repo {repo}`"));
            }
            if let Some(m) = milestone {
                lost.push("a milestone");
                let m = names::milestone(m);
                then.push(format!("`b42 milestone add {m} {n} --repo {repo}`"));
            }
            format!(
                "the issue {url} is open, but the database write failed: intake records the \
                 feature without {}; then run {}",
                lost.join(" and "),
                then.join(" and "),
                url = issue.url,
            )
        })?;
    Ok(issue)
}

/// Record the feature of `issue` as intake would, with its agent and its milestone.
async fn record(
    pool: &PgPool,
    repo_id: i64,
    issue: &NewIssue,
    text: &str,
    milestone: Option<i64>,
    agent: Option<&str>,
) -> Result<()> {
    let number = i32::try_from(issue.number)?;
    let (title, body) = title_and_body(text);
    // Intake may have been first; the row is then there already.
    store::insert_new(pool, repo_id, number, &title, &body).await?;
    let id: i64 =
        sqlx::query_scalar("select id from features where repo_id = $1 and issue_number = $2")
            .bind(repo_id)
            .bind(number)
            .fetch_one(pool)
            .await?;
    if agent.is_some() {
        agent_choice::set(pool, &Target::Feature(id), agent).await?;
    }
    if let Some(milestone) = milestone {
        milestone::add(pool, milestone, id).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys16_short_text_is_the_title_only() {
        assert_eq!(
            title_and_body(" Export as CSV \n"),
            ("Export as CSV".into(), String::new())
        );
    }

    #[test]
    fn sys16_longer_text_keeps_everything_in_the_body() {
        let (t, b) = title_and_body("Export\n\nas CSV, with a header");
        assert_eq!(t, "Export");
        assert_eq!(b, "Export\n\nas CSV, with a header");
    }

    #[test]
    fn sys16_a_long_first_line_is_cut_for_the_title() {
        let text = "x".repeat(150);
        let (t, b) = title_and_body(&text);
        assert_eq!(t.len(), 100);
        assert_eq!(b, text);
    }
}
