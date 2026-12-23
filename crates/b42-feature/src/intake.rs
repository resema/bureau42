//! SYS-16: record every open `feature` issue of a registered repository as
//! an `idea`.

use crate::ports::FeatureForge;
use crate::store;
use anyhow::{Context, Result};
use b42_bug::ports::RepoRef;
use sqlx::PgPool;

/// Record the open `feature` issues of `repo_id` not yet known; returns how
/// many were new. Safe to call repeatedly.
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
        }
    }
    Ok(new)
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
