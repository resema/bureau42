//! `b42 repo ...` and `b42 queue ...`, and the daemon's pass over all repos.

use crate::engine::{RunOpts, run_repo};
use crate::forge::QueueForge;
use anyhow::Result;
use clap::Subcommand;
use serde_json::json;
use sqlx::PgPool;
use std::fmt;

/// An error that carries the process exit code: 2 invalid input or not found,
/// 3 state conflict, 5 lock held.
#[derive(Debug)]
pub struct ExitError {
    pub code: i32,
    pub msg: String,
}

impl ExitError {
    pub fn new(code: i32, msg: impl Into<String>) -> Self {
        ExitError {
            code,
            msg: msg.into(),
        }
    }
}

impl fmt::Display for ExitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for ExitError {}

#[derive(Subcommand)]
pub enum RepoCmd {
    /// Register a repository
    Add {
        name: String,
        /// GitHub repository, owner/name
        #[arg(long)]
        github: String,
    },
    /// List repositories
    List,
}

#[derive(Subcommand)]
pub enum QueueCmd {
    /// Put a pull request in the merge queue; prints the entry id
    Add {
        repo: String,
        pr: i32,
        #[arg(long)]
        branch: Option<String>,
    },
    /// Show the queue of a repository
    Status {
        repo: String,
        #[arg(long)]
        json: bool,
    },
    /// Cancel a queued entry
    Cancel { id: i64 },
    /// Process the queue until it is empty
    Run {
        repo: String,
        #[arg(long, required = true)]
        once: bool,
        /// Seconds between two looks at the checks
        #[arg(long, default_value_t = 15)]
        poll_secs: u64,
        /// Seconds to wait for pending checks
        #[arg(long, default_value_t = 1800)]
        timeout_secs: u64,
    },
}

async fn repo_id(pool: &PgPool, name: &str) -> Result<i64> {
    sqlx::query_scalar("select id from repos where name = $1")
        .bind(name)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ExitError::new(2, format!("no repository named {name}")).into())
}

impl RepoCmd {
    pub async fn execute(self, pool: &PgPool) -> Result<()> {
        match self {
            RepoCmd::Add { name, github } => {
                let ok = github.split_once('/').is_some_and(|(o, n)| {
                    !o.is_empty() && !n.is_empty() && !n.contains('/') && !github.contains(' ')
                });
                if name.trim().is_empty() || !ok {
                    return Err(ExitError::new(2, "need a name and --github owner/name").into());
                }
                let done = sqlx::query(
                    "insert into repos (name, github) values ($1, $2) on conflict (name) do nothing",
                )
                .bind(&name)
                .bind(&github)
                .execute(pool)
                .await?;
                if done.rows_affected() == 0 {
                    return Err(
                        ExitError::new(2, format!("repository {name} exists already")).into(),
                    );
                }
            }
            RepoCmd::List => {
                let rows: Vec<(String, String)> =
                    sqlx::query_as("select name, github from repos order by id")
                        .fetch_all(pool)
                        .await?;
                for (name, github) in rows {
                    println!("{name} {github}");
                }
            }
        }
        Ok(())
    }
}

impl QueueCmd {
    pub async fn execute<F: QueueForge>(self, pool: &PgPool, forge: &F) -> Result<()> {
        match self {
            QueueCmd::Add { repo, pr, branch } => {
                if pr <= 0 {
                    return Err(ExitError::new(2, "pull request number must be positive").into());
                }
                let rid = repo_id(pool, &repo).await?;
                let id: Option<i64> = sqlx::query_scalar(
                    "insert into queue_entries (repo_id, pr_number, branch, state)
                     values ($1, $2, $3, 'queued')
                     on conflict (repo_id, pr_number)
                         where state in ('queued', 'updating', 'checking') do nothing
                     returning id",
                )
                .bind(rid)
                .bind(pr)
                .bind(branch.unwrap_or_default())
                .fetch_optional(pool)
                .await?;
                let Some(id) = id else {
                    return Err(
                        ExitError::new(3, format!("#{pr} is queued in {repo} already")).into(),
                    );
                };
                println!("{id}");
            }
            QueueCmd::Status { repo, json } => {
                let rid = repo_id(pool, &repo).await?;
                let rows: Vec<(i64, i32, String, String, Option<String>, String)> = sqlx::query_as(
                    "select id, pr_number, branch, state, merged_sha, detail
                     from queue_entries where repo_id = $1 order by id",
                )
                .bind(rid)
                .fetch_all(pool)
                .await?;
                if json {
                    let v: Vec<_> = rows
                        .iter()
                        .map(|(id, pr, branch, state, sha, detail)| {
                            json!({"id": id, "pr": pr, "branch": branch, "state": state,
                                   "merged_sha": sha, "detail": detail})
                        })
                        .collect();
                    println!("{}", serde_json::Value::Array(v));
                } else {
                    for (id, pr, _, state, sha, detail) in rows {
                        let mut line = format!("#{id} pr {pr} {state}");
                        if let Some(s) = sha {
                            line.push_str(&format!(" {s}"));
                        }
                        if !detail.is_empty() {
                            line.push_str(&format!(" ({detail})"));
                        }
                        println!("{line}");
                    }
                }
            }
            QueueCmd::Cancel { id } => {
                let done = sqlx::query(
                    "update queue_entries set state = 'cancelled', updated_at = now()
                     where id = $1 and state = 'queued'",
                )
                .bind(id)
                .execute(pool)
                .await?;
                if done.rows_affected() > 0 {
                    crate::protect::withdraw(pool, id, "the queue entry was cancelled").await?;
                } else {
                    let state: Option<String> =
                        sqlx::query_scalar("select state from queue_entries where id = $1")
                            .bind(id)
                            .fetch_optional(pool)
                            .await?;
                    return Err(match state {
                        None => ExitError::new(2, format!("no queue entry {id}")),
                        Some(s) => ExitError::new(3, format!("entry {id} is {s}, not queued")),
                    }
                    .into());
                }
            }
            QueueCmd::Run {
                repo,
                poll_secs,
                timeout_secs,
                ..
            } => {
                let opts = RunOpts {
                    poll: std::time::Duration::from_secs(poll_secs),
                    timeout: std::time::Duration::from_secs(timeout_secs),
                };
                let r = run_repo(pool, forge, &repo, &opts).await?;
                println!("merged {} failed {}", r.merged, r.failed);
            }
        }
        Ok(())
    }
}

/// One daemon pass: run the queue of every repository, skipping any whose
/// lock is held. Errors are reported on stderr and do not stop the pass.
pub async fn run_all<F: QueueForge>(pool: &PgPool, forge: &F, opts: &RunOpts) {
    let names: Vec<String> = match sqlx::query_scalar("select name from repos order by id")
        .fetch_all(pool)
        .await
    {
        Ok(n) => n,
        Err(e) => return eprintln!("b42d: queue: {e}"),
    };
    for name in names {
        if let Err(e) = run_repo(pool, forge, &name, opts).await {
            if e.downcast_ref::<ExitError>().is_some_and(|x| x.code == 5) {
                continue;
            }
            eprintln!("b42d: queue {name}: {e:#}");
        }
    }
}
