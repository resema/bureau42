//! The monitor (G4 B5, SYS-53, SYS-54; ADR-0019): plain daemon code, no LLM, no plan usage.
//!
//! Each pass reads the head of every registered repository's default branch. A head not read yet
//! gets its CI result read once. Once a day the CI of the head is run again, so the acceptance
//! tests run although nothing was merged. A red acceptance test (the `acceptance` key of
//! `bureau42.toml`)
//! opens one `bug` issue per test, none while an open one carries the same marker; the bug lane
//! takes it from there, and the feature's milestone stays open while the issue is.
//!
//! Only the head is read: merges between two passes, and all of a downtime, are judged once, at
//! the head they left (`ASSUMPTION`). A red head with no red acceptance test opens nothing and
//! raises nothing; it is said in the status line (Owner decision 2026-12-25).

use crate::accept::{bug_marker, check_accept_evidence};
use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ci_outage;
use b42_bug::policy::Policy;
use b42_bug::ports::{CiStatus, CodeHost, FailedTest, IssueForge, RepoRef};
use b42_bug::prompts::tail;
use b42_bug::testid;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// `ASSUMPTION` (G4 Q7): how often the acceptance tests run without a merge, in seconds.
pub const DAILY_SECS: i64 = 24 * 60 * 60;
/// After asking for a new run, its old result may still show for a moment.
const SETTLE_SECS: i64 = 60;

/// What the monitor needs from the forge beyond [`CodeHost`] and [`IssueForge`].
#[async_trait]
pub trait MainWatch: Send + Sync {
    /// The head commit of the default branch.
    async fn head_sha(&self, repo: &RepoRef) -> Result<String>;
    /// Run the CI of `sha` on the default branch again. The inner `Err` says why it cannot be
    /// (no run to repeat, too old); the outer one is a call to try again later.
    async fn rerun_ci(&self, repo: &RepoRef, sha: &str) -> Result<Result<(), String>>;
}

/// Unix seconds.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub struct Monitor {
    pool: PgPool,
    code: Arc<dyn CodeHost>,
    forge: Arc<dyn IssueForge>,
    watch: Arc<dyn MainWatch>,
    now: Clock,
}

#[derive(Debug, Default, sqlx::FromRow)]
struct Row {
    judged_sha: Option<String>,
    daily_at: Option<i64>,
    daily_sha: Option<String>,
    status: String,
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

impl Monitor {
    pub fn new(
        pool: PgPool,
        code: Arc<dyn CodeHost>,
        forge: Arc<dyn IssueForge>,
        watch: Arc<dyn MainWatch>,
    ) -> Monitor {
        Monitor {
            pool,
            code,
            forge,
            watch,
            now: Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64)
            }),
        }
    }

    /// Replace the time source (tests).
    pub fn with_clock(mut self, now: Clock) -> Monitor {
        self.now = now;
        self
    }

    /// One pass over one repository; returns the status line when it changed.
    pub async fn repo_pass(&self, repo_id: i64) -> Result<Option<String>> {
        let (id, name, github, default_branch): (i64, String, String, String) =
            sqlx::query_as("select id, name, github, default_branch from repos where id = $1")
                .bind(repo_id)
                .fetch_one(&self.pool)
                .await?;
        let repo = RepoRef {
            id,
            name,
            github,
            default_branch,
        };
        self.close_fixed(&repo).await?;
        sqlx::query(
            "insert into monitor (repo_id, daily_at) values ($1, to_timestamp($2)) \
             on conflict do nothing",
        )
        .bind(repo.id)
        .bind((self.now)())
        .execute(&self.pool)
        .await?;
        let mut row: Row = sqlx::query_as(
            "select judged_sha, extract(epoch from daily_at)::bigint as daily_at, daily_sha, \
             status from monitor where repo_id = $1",
        )
        .bind(repo.id)
        .fetch_one(&self.pool)
        .await?;
        let before = row.status.clone();
        self.step(&repo, &mut row).await?;
        sqlx::query(
            "update monitor set judged_sha = $2, daily_at = to_timestamp($3), daily_sha = $4, \
             status = $5 where repo_id = $1",
        )
        .bind(repo.id)
        .bind(&row.judged_sha)
        .bind(row.daily_at)
        .bind(&row.daily_sha)
        .bind(&row.status)
        .execute(&self.pool)
        .await?;
        Ok((row.status != before).then(|| format!("{}: {}", repo.name, row.status)))
    }

    async fn policy(&self, repo: &RepoRef) -> Result<Policy> {
        let toml = self
            .code
            .read_file(repo, &repo.default_branch, "bureau42.toml")
            .await?;
        Policy::from_toml(toml.as_deref())
    }

    async fn step(&self, repo: &RepoRef, row: &mut Row) -> Result<()> {
        let now = (self.now)();
        let head = self.watch.head_sha(repo).await?;
        if row.daily_sha.as_ref() != Some(&head) {
            // A merge overtook the daily run; the new head is judged like any other.
            row.daily_sha = None;
        }
        let accepted: Vec<i32> = sqlx::query_scalar(
            "select issue_number from features where repo_id = $1 and state = 'accepted' \
             order by issue_number",
        )
        .bind(repo.id)
        .fetch_all(&self.pool)
        .await?;
        let judged = row.judged_sha.as_ref() == Some(&head);
        let due = row.daily_at.is_none_or(|at| now - at >= DAILY_SECS);
        if judged && due && row.daily_sha.is_none() && !accepted.is_empty() {
            let asked = self.watch.rerun_ci(repo, &head).await?;
            // Also when it cannot be: the next try is tomorrow, not the next pass.
            row.daily_at = Some(now);
            match asked {
                Ok(()) => {
                    row.status = format!("daily run of main {} started", short(&head));
                    row.daily_sha = Some(head);
                    row.judged_sha = None;
                }
                Err(why) => row.status = format!("daily run could not start: {why}"),
            }
            return Ok(());
        }
        let settling =
            row.daily_sha.is_some() && row.daily_at.is_some_and(|at| now - at < SETTLE_SECS);
        if judged || settling {
            return Ok(());
        }
        let at = format!("main {}", short(&head));
        let status = self.code.main_ci_status(repo, &head).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &head).await?;
        }
        row.status = match status {
            // #182: nothing was tested. The lanes tell the owner; the monitor has no Inbox.
            CiStatus::NotStarted { reason, .. } => {
                if ci_outage::waits(&self.pool, repo.id, &head).await?
                    && let Err(e) = self.code.restart_ci(repo, &head).await
                {
                    eprintln!("b42: cannot run CI of {head} again: {e:#}");
                }
                row.status = format!("{at}: CI does not run: {reason}");
                return Ok(());
            }
            CiStatus::Pending => {
                row.status = format!("{at} waits for CI");
                return Ok(());
            }
            CiStatus::Success { .. } => self.green(repo, &head, &accepted, &at).await?,
            CiStatus::Failure { url, failed, .. } => {
                self.red(repo, &head, &url, &failed, &at).await?
            }
        };
        row.judged_sha = Some(head);
        row.daily_sha = None;
        Ok(())
    }

    /// Green proves the scenarios only if the report shows them: say so when it does not.
    async fn green(&self, repo: &RepoRef, sha: &str, accepted: &[i32], at: &str) -> Result<String> {
        if accepted.is_empty() {
            return Ok(format!("{at} green"));
        }
        let cases = match self.code.ci_tests(repo, sha).await? {
            Ok(c) => c,
            Err(why) => return Ok(format!("{at} green, but the tests cannot be seen: {why}")),
        };
        let policy = self.policy(repo).await?;
        let missing: Vec<String> = accepted
            .iter()
            .filter(|n| check_accept_evidence(&policy.acceptance(**n), &[], &cases).is_err())
            .map(|n| format!("#{n}"))
            .collect();
        Ok(if missing.is_empty() {
            format!("{at} green")
        } else {
            format!(
                "{at} green, but no acceptance test passed for feature {}",
                missing.join(", ")
            )
        })
    }

    /// SYS-54: one `bug` issue per red acceptance test of a `built` or `accepted` feature.
    /// `built` covers the red `main` right after the Accept merge (owner, 2026-12-25).
    async fn red(
        &self,
        repo: &RepoRef,
        sha: &str,
        url: &str,
        failed: &[FailedTest],
        at: &str,
    ) -> Result<String> {
        let features: Vec<(i64, i32, String)> = sqlx::query_as(
            "select id, issue_number, title from features \
             where repo_id = $1 and state in ('built', 'accepted')",
        )
        .bind(repo.id)
        .fetch_all(&self.pool)
        .await?;
        let policy = self.policy(repo).await?;
        let mut open = None;
        let mut bugs = vec![];
        for t in failed {
            let Some((id, n, title)) = features
                .iter()
                .find(|f| policy.acceptance(f.1).owns(&t.classname))
            else {
                continue;
            };
            let test = testid::test_id(&t.classname, &t.name);
            let marker = bug_marker(*n, &test);
            let known: Option<i32> = sqlx::query_scalar(
                "select issue_number from monitor_bugs \
                 where feature_id = $1 and test = $2 and closed_at is null",
            )
            .bind(id)
            .bind(&test)
            .fetch_optional(&self.pool)
            .await?;
            let issue = match known {
                Some(i) => i,
                None => {
                    if open.is_none() {
                        open = Some(self.forge.open_bugs(repo).await?);
                    }
                    let same = open.iter().flatten().find(|i| i.body.contains(&marker));
                    let issue = match same {
                        Some(i) => i.number,
                        None => {
                            let body = format!(
                                "The acceptance test `{test}` of feature #{n} \"{title}\" is red \
                                 on `{}` at {sha}.\n\nCI run: {url}\n\nThe test stands for the \
                                 feature's acceptance demo: fix the code so that it passes, do \
                                 not change the test.\n\n```text\n{}\n```\n\n{marker}\n",
                                repo.default_branch,
                                tail(&format!("{}\n{}", t.message, t.details)),
                            );
                            let title = format!(
                                "Acceptance test {} of feature #{n} \"{title}\" is red",
                                t.name
                            );
                            self.forge.create_bug(repo, &title, &body).await?
                        }
                    };
                    sqlx::query(
                        "insert into monitor_bugs (feature_id, issue_number, test) \
                         values ($1, $2, $3) on conflict (feature_id, issue_number, test) \
                         do update set closed_at = null",
                    )
                    .bind(id)
                    .bind(issue)
                    .bind(&test)
                    .execute(&self.pool)
                    .await?;
                    issue
                }
            };
            bugs.push(format!("#{issue}"));
        }
        bugs.sort();
        bugs.dedup();
        Ok(if bugs.is_empty() {
            format!("{at} red with no red acceptance test, no bug opened: {url}")
        } else {
            format!("{at} red on acceptance tests, bug {}", bugs.join(", "))
        })
    }

    /// Close the rows whose issue is no longer open (the bug lane closed it, or the owner).
    async fn close_fixed(&self, repo: &RepoRef) -> Result<()> {
        let rows: Vec<i32> = sqlx::query_scalar(
            "select distinct m.issue_number from monitor_bugs m \
             join features f on f.id = m.feature_id \
             where f.repo_id = $1 and m.closed_at is null",
        )
        .bind(repo.id)
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let open: Vec<i32> = self
            .forge
            .open_bugs(repo)
            .await?
            .iter()
            .map(|i| i.number)
            .collect();
        for issue in rows.into_iter().filter(|i| !open.contains(i)) {
            sqlx::query(
                "update monitor_bugs m set closed_at = now() from features f \
                 where f.id = m.feature_id and f.repo_id = $1 and m.issue_number = $2 \
                 and m.closed_at is null",
            )
            .bind(repo.id)
            .bind(issue)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }
}

/// One line per repository the monitor has seen.
pub async fn status(pool: &PgPool) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "select r.name || ': ' || m.status from monitor m join repos r on r.id = m.repo_id \
         order by r.id",
    )
    .fetch_all(pool)
    .await?)
}

/// Make the daily run due now; the daemon's next pass starts it. Returns the repositories marked.
pub async fn run_now(pool: &PgPool) -> Result<u64> {
    Ok(sqlx::query("update monitor set daily_at = null")
        .execute(pool)
        .await?
        .rows_affected())
}
