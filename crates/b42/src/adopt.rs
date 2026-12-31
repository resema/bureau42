//! `b42 adopt <issue>` (arc42 6 "`b42 adopt`", ADR-0065): the owner takes on an issue someone
//! else wrote. It reads GitHub, writes the adoption in one transaction and prints what it took.

use crate::refuse;
use anyhow::{Context, Result};
use b42_store::adoptions::{self, Adoption};
use sqlx::PgPool;

/// Adopt issue `number` of `repo` (`owner/name`, or else the only registered repository).
pub async fn command(number: i32, repo: Option<&str>) -> Result<i32> {
    let pool = b42_store::connect_from_env().await?;
    let (repo_id, github) = repository(&pool, repo).await?;

    let issue = b42_gh::issue::read(&b42_gh::Gh::default(), &github, number).await?;
    let what = format!("issue #{number} of {github}");
    if issue.pull_request {
        return refuse(format!(
            "#{number} of {github} is a pull request, not an issue"
        ));
    }
    if !issue.open {
        return refuse(format!("{what} is closed"));
    }
    if !issue.complete {
        return refuse(format!(
            "the history of {what} is not complete: GitHub showed only a part of its changes"
        ));
    }
    let labelled = issue
        .labels
        .iter()
        .any(|l| l.eq_ignore_ascii_case("bug") || l.eq_ignore_ascii_case("feature"));
    // Times of one fixed form compare as text.
    let changed_at = issue.changes.into_iter().map(|c| c.at).max();
    let adoption = Adoption {
        title: issue.title,
        body: issue.body,
        changed_at: changed_at.unwrap_or(issue.created_at),
    };

    let kept = write(&pool, repo_id, number, &adoption)
        .await
        .with_context(|| format!("cannot adopt {what}; nothing was written"))?;

    // What the command says comes before the issue's text, so that the text cannot pose as it.
    println!("adopted {what}");
    if !labelled {
        println!(
            "it has neither the label `bug` nor `feature`: nothing starts until it has one of them"
        );
    }
    for kind in kept {
        println!("the recorded {kind} keeps its older text: that text was taken for a step");
    }
    println!();
    println!("title: {}", visible(&adoption.title));
    println!();
    let lines: Vec<String> = adoption
        .body
        .replace("\r\n", "\n")
        .split('\n')
        .map(visible)
        .collect();
    println!("{}", lines.join("\n"));
    Ok(0)
}

/// The id and `owner/name` of `--repo`, or of the only registered repository.
async fn repository(pool: &PgPool, repo: Option<&str>) -> Result<(i64, String)> {
    let mut repos: Vec<(i64, String)> = sqlx::query_as("select id, github from repos order by id")
        .fetch_all(pool)
        .await?;
    match repo {
        Some(name) => match repos.into_iter().find(|(_, github)| github == name) {
            Some(found) => Ok(found),
            None => refuse(format!("{name} is not a registered repository")),
        },
        None if repos.len() == 1 => Ok(repos.remove(0)),
        None => refuse(format!(
            "{} repositories are registered; pass --repo owner/name",
            repos.len()
        )),
    }
}

/// All that an adoption writes, in one transaction. Gives the kinds of recorded work that keep
/// their older text.
async fn write(
    pool: &PgPool,
    repo_id: i64,
    number: i32,
    adoption: &Adoption,
) -> Result<Vec<&'static str>> {
    let mut tx = pool.begin().await?;
    adoptions::save(&mut tx, repo_id, number, adoption).await?;
    let kept = adoptions::replace_untaken_text(&mut tx, repo_id, number, adoption).await?;
    adoptions::close_left_alone(&mut tx, repo_id, number, "owner").await?;
    adoptions::forget_left_alone(&mut tx, repo_id, number).await?;
    tx.commit().await?;
    Ok(kept)
}

/// `text` with every control and invisible format character as an escape (`\u{1b}`).
fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || invisible(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Unicode's format characters (category `Cf`), the line and paragraph separators, and other
/// characters that show as nothing.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}
