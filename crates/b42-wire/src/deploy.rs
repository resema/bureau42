//! The `deploy` item of the Inbox (SYS-66): when a green `main` of bureau42's own repository is
//! ahead of the running commit, one item offers it. Nothing is deployed without `approve`.

use crate::github::GitHub;
use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_bug::ports::{CiStatus, CodeHost, RepoRef};
use b42_inbox::Notifier;
use sqlx::PgPool;

const MIGRATIONS: &str = "crates/b42-store/migrations";

/// What an offer needs of GitHub.
#[async_trait]
pub trait MainState: Send + Sync {
    /// The head of the default branch, and whether its CI is green.
    async fn head(&self, repo: &RepoRef) -> Result<(String, bool)>;
    /// The pull requests (else the commits) `head` has and `base` lacks; empty when `head` is
    /// not ahead.
    async fn titles(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Vec<String>>;
    async fn migrations(&self, repo: &RepoRef, at: &str) -> Result<Vec<String>>;
}

/// The titles of a compare's commit messages, oldest first: of a merge commit of a pull request
/// its number and title; of a squash its first line. Plain commits when there is neither.
fn titles_of<'a>(messages: impl Iterator<Item = &'a str>) -> Vec<String> {
    let all: Vec<&str> = messages.collect();
    let merged: Vec<String> = all
        .iter()
        .filter_map(|m| {
            let mut lines = m.lines();
            let rest = lines.next()?.strip_prefix("Merge pull request #")?;
            let number = rest.split_whitespace().next()?;
            let title = lines.find(|l| !l.trim().is_empty()).unwrap_or(rest);
            Some(format!("#{number} {}", title.trim()))
        })
        .collect();
    if !merged.is_empty() {
        return merged;
    }
    all.iter()
        .filter_map(|m| m.lines().next().map(str::to_owned))
        .collect()
}

#[async_trait]
impl MainState for GitHub {
    async fn head(&self, repo: &RepoRef) -> Result<(String, bool)> {
        let sha = self.main_head(repo).await?;
        let green = matches!(
            self.main_ci_status(repo, &sha).await?,
            CiStatus::Success { .. }
        );
        Ok((sha, green))
    }

    async fn titles(&self, repo: &RepoRef, base: &str, head: &str) -> Result<Vec<String>> {
        let path = format!("repos/{}/compare/{base}...{head}", repo.github);
        let Some(v) = self.gh.api_opt(&path).await? else {
            return Ok(Vec::new());
        };
        let commits = v["commits"].as_array().context("compare has no commits")?;
        Ok(titles_of(
            commits
                .iter()
                .filter_map(|c| c["commit"]["message"].as_str()),
        ))
    }

    async fn migrations(&self, repo: &RepoRef, at: &str) -> Result<Vec<String>> {
        self.list_dir(repo, at, MIGRATIONS).await
    }
}

pub struct Offers<'a> {
    pub pool: &'a PgPool,
    pub host: &'a dyn MainState,
    pub notifier: &'a dyn Notifier,
    /// Name or `owner/name` of the registered repository that is bureau42's own.
    pub repo: &'a str,
    /// The commit that runs.
    pub running: &'a str,
    /// Start `b42 deploy <sha>`, detached.
    pub start: &'a (dyn Fn(&str) -> Result<()> + Sync),
}

impl Offers<'_> {
    pub async fn pass(&self) -> Result<()> {
        // A deploy is going on: the database may still be put back.
        if b42_store::hold::held(self.pool).await?.is_some() {
            return Ok(());
        }
        let row: Option<(i64, String, String, String)> = sqlx::query_as(
            "select id, name, github, default_branch from repos where name = $1 or github = $1",
        )
        .bind(self.repo)
        .fetch_optional(self.pool)
        .await?;
        let Some((id, name, github, default_branch)) = row else {
            return Ok(());
        };
        let repo = RepoRef {
            id,
            name,
            github,
            default_branch,
        };
        self.start_approved(&repo).await?;
        let (head, green) = self.host.head(&repo).await?;
        let offered: bool =
            sqlx::query_scalar("select exists (select 1 from deploy_offers where sha = $1)")
                .bind(&head)
                .fetch_one(self.pool)
                .await?;
        if head == self.running || offered || !green {
            return Ok(());
        }
        let titles = self.host.titles(&repo, self.running, &head).await?;
        if titles.is_empty() {
            return Ok(());
        }
        let before = self.host.migrations(&repo, self.running).await?;
        let new: Vec<String> = self
            .host
            .migrations(&repo, &head)
            .await?
            .into_iter()
            .filter(|m| !before.contains(m))
            .collect();
        let migrations = if new.is_empty() {
            "No database migration.".to_owned()
        } else {
            format!("Database migrations: {}.", new.join(", "))
        };
        let short = &head[..head.len().min(7)];
        let title = format!("Deploy {short}");
        let body = format!(
            "Since the running build {}:\n\n- {}\n\n{migrations}\n\napprove: back up, switch, \
             and go back by itself when the new build is unhealthy. later: wait for the next \
             green main.",
            &self.running[..self.running.len().min(7)],
            titles.join("\n- "),
        );
        let mut tx = self.pool.begin().await?;
        // One open item: the offer of an older commit goes.
        let old: Vec<i64> = sqlx::query_scalar(
            "select i.id from inbox_items i join deploy_offers o on o.inbox_item_id = i.id \
             where i.answer is null for update of i",
        )
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("delete from deploy_offers where inbox_item_id = any($1)")
            .bind(&old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from inbox_items where id = any($1)")
            .bind(&old)
            .execute(&mut *tx)
            .await?;
        let item: i64 = sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ('deploy', $1, $2, $3, '{approve,later}', $4) returning id",
        )
        .bind(&repo.name)
        .bind(&title)
        .bind(b42_inbox::store::cut_body(&body))
        .bind(repo.id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, $2)")
            .bind(item)
            .bind(&head)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.notifier
            .notify(&format!("{} needs you", repo.name), &title);
        Ok(())
    }

    /// Starts the newest approved offer that is ahead of the running build. An approved offer
    /// the running build already has (a newer build went live meanwhile) is only marked
    /// started: deploying it would go back (#275).
    async fn start_approved(&self, repo: &RepoRef) -> Result<()> {
        let approved: Vec<(i64, String)> = sqlx::query_as(
            "select o.inbox_item_id, o.sha from deploy_offers o \
             join inbox_items i on i.id = o.inbox_item_id \
             where i.answer = 'approve' and not o.started order by 1 desc",
        )
        .fetch_all(self.pool)
        .await?;
        let mut deployed = false;
        for (item, sha) in approved {
            if !deployed
                && sha != self.running
                && !self.host.titles(repo, self.running, &sha).await?.is_empty()
            {
                (self.start)(&sha)?;
                deployed = true;
            }
            sqlx::query("update deploy_offers set started = true where inbox_item_id = $1")
                .bind(item)
                .execute(self.pool)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::titles_of;

    #[test]
    fn sys66_titles_are_the_merged_pull_requests_else_the_commits() {
        let merge = "Merge pull request #12 from resema/x\n\nfix: a bug";
        assert_eq!(
            titles_of(["wip", merge].into_iter()),
            vec!["#12 fix: a bug"]
        );
        assert_eq!(
            titles_of(["docs: x (#3)\n\nbody"].into_iter()),
            vec!["docs: x (#3)"]
        );
    }
}
