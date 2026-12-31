//! SYS-16: record every open `feature` issue of a registered repository as
//! an `idea`, and follow the owner's later edits of it (#260).

use crate::ports::FeatureForge;
use crate::state::State;
use crate::store;
use anyhow::{Context, Result};
use b42_bug::ports::{Issue, RepoRef};
use sqlx::PgPool;

/// Record the open `feature` issues of `repo_id` not yet known; returns how
/// many were new. An edit of a known issue updates a feature not yet shaped,
/// and else raises an Inbox item. Safe to call repeatedly.
pub async fn intake(pool: &PgPool, forge: &dyn FeatureForge, repo_id: i64) -> Result<usize> {
    let (id, name, github, default_branch): (i64, String, String, String) =
        sqlx::query_as("select id, name, github, default_branch from repos where id = $1")
            .bind(repo_id)
            .fetch_one(pool)
            .await
            .context("unknown repo")?;
    let repo = RepoRef {
        id,
        name,
        github,
        default_branch,
    };
    let mut new = 0;
    for i in forge.open_features(&repo).await? {
        if store::insert_new(pool, repo.id, i.number, &i.title, &i.body).await? {
            new += 1;
        } else {
            follow_edit(pool, forge, &repo, &i).await?;
        }
    }
    Ok(new)
}

/// The issue of a known feature may have been edited. The listing already
/// leaves out a body another account changed (#183); a title is checked here.
async fn follow_edit(
    pool: &PgPool,
    forge: &dyn FeatureForge,
    repo: &RepoRef,
    issue: &Issue,
) -> Result<()> {
    let known: Option<(i64, String, String)> = sqlx::query_as(
        "select id, title, body from features where repo_id = $1 and issue_number = $2",
    )
    .bind(repo.id)
    .bind(issue.number)
    .fetch_optional(pool)
    .await?;
    let Some((id, old_title, old_body)) = known else {
        return Ok(());
    };
    let mut title = issue.title.as_str();
    if title != old_title && !forge.title_by_owner(repo, issue.number).await? {
        title = &old_title;
    }
    if title == old_title && issue.body == old_body {
        return Ok(());
    }
    // The state is tested by the update itself: the feature lane runs beside this.
    // ASSUMPTION: an exception raised while `idea` is not yet shaped either.
    let updated = sqlx::query(
        "update features set title = $2, body = $3, updated_at = now() where id = $1 \
         and (state = 'idea' or (state = 'exception' and resume_state = 'idea'))",
    )
    .bind(id)
    .bind(title)
    .bind(&issue.body)
    .execute(pool)
    .await?
    .rows_affected();
    if updated == 1 {
        return Ok(());
    }
    let feature = store::get(pool, id).await?.context("feature is gone")?;
    if matches!(feature.state()?, State::Accepted | State::Dropped) {
        return Ok(());
    }
    raise_edit(pool, forge, repo.id, issue.number, title, &issue.body).await
}

/// ASSUMPTION: a feature already in design is not changed; the owner is told,
/// once per edited text.
async fn raise_edit(
    pool: &PgPool,
    forge: &dyn FeatureForge,
    repo_id: i64,
    number: i32,
    title: &str,
    body: &str,
) -> Result<()> {
    let subject = format!("feature #{number}");
    let head = format!("F{number}: its issue was edited after it was shaped");
    // SYS-30: the item holds the new text itself, not a link.
    let text = format!(
        "The issue of feature F{number} was edited. The feature keeps the text it had, so its \
         design does not follow the edit. If the change matters, give it as your note when \
         you send a step back.\n\nNew title: {title}\n\nNew body:\n\n{body}\n"
    );
    let added = sqlx::query(
        "insert into inbox_items (kind, subject, title, body, options, repo_id) \
         select 'exception', $1, $2, $3, '{ok}', $4 where not exists \
         (select 1 from inbox_items where repo_id = $4 and subject = $1 and body = $3)",
    )
    .bind(&subject)
    .bind(&head)
    .bind(&text)
    .bind(repo_id)
    .execute(pool)
    .await?
    .rows_affected();
    if added == 1 {
        forge.notify(&format!("{subject} needs you"), &head).await;
    }
    Ok(())
}

/// `intake` for every registered repository. One repository failing does not
/// stop the others; the first error is returned at the end.
pub async fn intake_all(pool: &PgPool, forge: &dyn FeatureForge) -> Result<usize> {
    let repos: Vec<i64> = sqlx::query_scalar("select id from repos order by id")
        .fetch_all(pool)
        .await?;
    let (mut new, mut first_err) = (0, None);
    for repo in repos {
        match intake(pool, forge, repo).await {
            Ok(n) => new += n,
            Err(e) => {
                first_err.get_or_insert(e.context(format!("features of repo {repo}")));
            }
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(new),
    }
}
