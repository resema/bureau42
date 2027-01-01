//! Prepare the entire undo in a daemon-owned clone before publishing anything.

use crate::github::GitHub;
use anyhow::{Result, ensure};
use b42_auto::undo::{MergedPull, Revert, Reverter};
use b42_bug::ports::{CodeHost, RepoRef};
use b42_runner::workspace::{self, git};
use sqlx::PgPool;
use std::path::Path;

pub struct LiveReverter<'a> {
    host: &'a dyn CodeHost,
    repo: &'a RepoRef,
    db: &'a PgPool,
    url: String,
}

impl<'a> LiveReverter<'a> {
    pub fn new(github: &'a GitHub, repo: &'a RepoRef, db: &'a PgPool) -> Self {
        Self::from_host(github, repo, db, &github.git_base)
    }

    /// Lanes can use their existing code port without downcasting it to GitHub.
    pub fn from_host(
        host: &'a dyn CodeHost,
        repo: &'a RepoRef,
        db: &'a PgPool,
        git_base: &str,
    ) -> Self {
        Self {
            host,
            repo,
            db,
            url: format!("{git_base}/{}.git", repo.github),
        }
    }
}

fn migration(path: &str) -> Option<i64> {
    let (dir, file) = path.rsplit_once('/')?;
    if dir.rsplit('/').next()? != "migrations" || !file.ends_with(".sql") {
        return None;
    }
    file.split_once('_')?.0.parse().ok()
}

fn prepare(
    dir: &Path,
    url: &str,
    base: &str,
    pulls: &[(i32, String)],
    title: &str,
) -> Result<Result<String, String>> {
    workspace::prepare(url, base, dir)?;
    workspace::fetch_merge_head(url, dir, base)?;
    for (number, sha) in pulls.iter().rev() {
        ensure!(
            sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid merge SHA for #{number}"
        );
        git(dir, &["merge-base", "--is-ancestor", sha, "HEAD"])?;
        // Parent one is the default branch before the merge. Keep all
        // inverses in the index so no intermediate result can be pushed.
        if let Err(err) = git(dir, &["revert", "--no-commit", "-m", "1", sha]) {
            let paths = git(dir, &["diff", "--name-only", "--diff-filter=U"])?;
            if paths.is_empty() {
                return Err(err);
            }
            return Ok(Err(format!("Conflict reverting #{number}: {paths}")));
        }
    }
    let paths = git(
        dir,
        &["diff", "--cached", "--name-only", "--no-renames", "-z"],
    )?;
    if paths.is_empty() {
        return Ok(Err("No changes remain to revert".into()));
    }
    git(
        dir,
        &[
            "-c",
            "user.name=bureau42",
            "-c",
            "user.email=bureau42@localhost",
            "commit",
            "-m",
            title,
        ],
    )?;
    Ok(Ok(paths))
}

impl Reverter for LiveReverter<'_> {
    async fn revert(&self, decision: i64, merged: &[MergedPull]) -> Result<Revert> {
        let branch = format!("undo/{decision}");
        ensure!(
            branch != self.repo.default_branch,
            "cannot push to the default branch"
        );
        let title = format!("Undo decision {decision}");
        let body = merged
            .iter()
            .map(|p| format!("Revert #{} ({})\n", p.number, p.sha))
            .collect::<String>();
        let pulls = merged
            .iter()
            .map(|p| (p.number, p.sha.clone()))
            .collect::<Vec<_>>();
        let url = self.url.clone();
        let base = self.repo.default_branch.clone();
        let message = title.clone();
        let (dir, result) = tokio::task::spawn_blocking(move || {
            let dir = tempfile::tempdir()?;
            let result = prepare(dir.path(), &url, &base, &pulls, &message)?;
            anyhow::Ok((dir, result))
        })
        .await??;
        let paths = match result {
            Ok(paths) => paths,
            Err(reason) => return Ok(Revert::Conflict(reason)),
        };
        for path in paths.split('\0') {
            if let Some(version) = migration(path) {
                let applied: bool = sqlx::query_scalar(
                    "select exists(select 1 from _sqlx_migrations where version = $1 and success)",
                )
                .bind(version)
                .fetch_one(self.db)
                .await?;
                if applied {
                    return Ok(Revert::AppliedMigration(format!(
                        "Migration {path} has already run"
                    )));
                }
            }
        }
        self.host
            .push_branch(self.repo, dir.path(), &branch, false)
            .await?;
        let pr = self.host.open_pr(self.repo, &branch, &title, &body).await?;
        Ok(Revert::Opened(pr))
    }
}
