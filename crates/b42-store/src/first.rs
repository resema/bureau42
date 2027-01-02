//! A chosen bug first (F188, ADR-0043): the one bug put first, when it holds and
//! what it waits for (arc42 05 "A chosen bug first").

use crate::agent_choice::{self, Target};
use crate::{hold, usage};
use anyhow::{Context, Result, bail, ensure};
use sqlx::{PgExecutor, PgPool};

/// The chosen bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct First {
    pub bug_id: i64,
    /// The name of its repository.
    pub repo: String,
    /// Its issue number.
    pub issue: i32,
}

/// What the chosen bug waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// A deploy's hold.
    Deploy,
    /// A hit usage limit; `until` is its end, `HH:MM`.
    UsageLimit { until: String },
    /// No current reading, and why the usage cannot be read.
    UsageUnreadable { why: String },
    /// No current reading and no recorded read error.
    UsageUnknown,
    /// The plan window; `frees_at` only when the window alone is at the limit.
    PlanWindow { frees_at: Option<String> },
    /// The seven day window is at its limit (#233).
    WeekWindow(usage::WeekHold),
    /// CI, while the bug is `reproducing`.
    Ci,
    /// The running step of another bug of its repository.
    OtherBug,
    /// The window cannot be judged.
    Unjudged { error: String },
}

impl std::fmt::Display for Wait {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Wait::Deploy => f.write_str("a deploy holds new runs"),
            Wait::UsageLimit { until } => {
                write!(f, "Claude's usage limit was hit, it ends at {until}")
            }
            Wait::UsageUnreadable { why } => write!(f, "the plan usage cannot be read: {why}"),
            Wait::UsageUnknown => f.write_str("the plan usage is not known yet"),
            Wait::PlanWindow {
                frees_at: Some(at), ..
            } => write!(f, "the plan window is at its limit, it resets at {at}"),
            Wait::PlanWindow { frees_at: None } => {
                f.write_str("the plan window has no room beside the runs in flight")
            }
            Wait::WeekWindow(week) => {
                write!(f, "{week}, new runs wait until {}", week.frees_at)
            }
            Wait::Ci => f.write_str("CI of the bug's test"),
            Wait::OtherBug => f.write_str("the running step of another bug of its repository"),
            Wait::Unjudged { error } => write!(f, "the plan window cannot be judged: {error}"),
        }
    }
}

/// Put the bug with issue number `issue` first, or refuse and say why.
pub async fn choose(pool: &PgPool, issue: i32, repo: Option<&str>) -> Result<First> {
    let mut tx = pool.begin().await?;
    hold::lock(&mut tx).await?;
    let found: Vec<(i64, String, String, bool, bool)> = sqlx::query_as(
        "select b.id, r.name, b.state, coalesce(b.detail = 'dropped' \
                    or (b.resume_state is null and b.detail like 'dropped: %'), false), \
                exists (select 1 from step_runs s \
                        where s.bug_id = b.id and s.status = 'running') \
         from bugs b join repos r on r.id = b.repo_id \
         where b.issue_number = $1 and ($2::text is null or r.name = $2) \
         order by r.name",
    )
    .bind(issue)
    .bind(repo)
    .fetch_all(&mut *tx)
    .await
    .context("cannot read the bugs")?;
    if found.len() > 1 {
        let names: Vec<&str> = found.iter().map(|b| b.1.as_str()).collect();
        bail!(
            "bug #{issue} is in the repositories {}: name one",
            names.join(", ")
        );
    }
    let Some((bug_id, name, state, dropped, running)) = found.into_iter().next() else {
        match repo {
            Some(repo) => bail!("no recorded bug #{issue} in the repository {repo}"),
            None => bail!("no recorded bug #{issue}"),
        }
    };
    match state.as_str() {
        "fixing" | "green" | "queued" | "done" => bail!("bug #{issue} is {state}"),
        "exception" if dropped => bail!("bug #{issue} is dropped (exception)"),
        "exception" => bail!("bug #{issue} is in exception: answer that first"),
        _ => {}
    }
    ensure!(!running, "a step of bug #{issue} is running");
    sqlx::query("delete from bug_first where bug_id <> $1")
        .bind(bug_id)
        .execute(&mut *tx)
        .await
        .context("cannot replace the chosen bug")?;
    sqlx::query("insert into bug_first (bug_id) values ($1) on conflict do nothing")
        .bind(bug_id)
        .execute(&mut *tx)
        .await
        .context("cannot record the chosen bug")?;
    tx.commit().await?;
    Ok(First {
        bug_id,
        repo: name,
        issue,
    })
}

/// The choice, if there is one.
pub async fn read<'e>(db: impl PgExecutor<'e>) -> Result<Option<First>> {
    let row: Option<(i64, String, i32)> = sqlx::query_as(
        "select b.id, r.name, b.issue_number from bug_first f \
         join bugs b on b.id = f.bug_id join repos r on r.id = b.repo_id",
    )
    .fetch_optional(db)
    .await
    .context("cannot read the chosen bug")?;
    Ok(row.map(|(bug_id, repo, issue)| First {
        bug_id,
        repo,
        issue,
    }))
}

/// Delete the choice.
pub async fn delete<'e>(db: impl PgExecutor<'e>) -> Result<()> {
    sqlx::query("delete from bug_first")
        .execute(db)
        .await
        .context("cannot delete the chosen bug")?;
    Ok(())
}

/// Whether there is a choice and it holds the runs of features. Not while another bug's step
/// runs in the chosen bug's repository: the bug lane runs one step at a time, so no run of a
/// feature takes the chosen bug's turn (#442).
pub async fn holds<'e>(db: impl PgExecutor<'e>) -> Result<bool> {
    sqlx::query_scalar(
        "select exists (select 1 from bug_first f join bugs b on b.id = f.bug_id \
         where b.state in ('recorded', 'red') \
           and not exists (select 1 from step_runs s join bugs r on r.id = s.bug_id \
                           where s.status = 'running' and r.repo_id = b.repo_id))",
    )
    .fetch_one(db)
    .await
    .context("cannot read whether the chosen bug holds")
}

/// Whether there is a choice and it holds the runs of other bugs: also while it waits for the
/// bug lane, so that its step is the next bug step to start.
pub async fn holds_bugs<'e>(db: impl PgExecutor<'e>) -> Result<bool> {
    sqlx::query_scalar(
        "select exists (select 1 from bug_first f join bugs b on b.id = f.bug_id \
         where b.state in ('recorded', 'red') \
           and not exists (select 1 from step_runs s \
                           where s.bug_id = b.id and s.status = 'running'))",
    )
    .fetch_one(db)
    .await
    .context("cannot read whether the chosen bug holds")
}

/// What the chosen bug waits for; `None`: nothing.
pub async fn waits_for(pool: &PgPool, window_pu: f64) -> Result<Option<Wait>> {
    let chosen: Option<(i64, i64, String)> = sqlx::query_as(
        "select b.id, b.repo_id, b.state from bug_first f join bugs b on b.id = f.bug_id",
    )
    .fetch_optional(pool)
    .await
    .context("cannot read the chosen bug")?;
    let Some((bug_id, repo_id, state)) = chosen else {
        return Ok(None);
    };
    if hold::held(pool).await?.is_some() {
        return Ok(Some(Wait::Deploy));
    }
    // F407: a bug on another CLI than Claude waits for nothing of Claude's. ASSUMPTION: that
    // CLI's own limit is not named here, the daemon judges it.
    let chosen = agent_choice::chosen(pool, &Target::Bug(bug_id)).await?;
    if chosen.is_some_and(|agent| agent != "claude") {
        return behind(pool, bug_id, repo_id, &state).await;
    }
    // Before the hit limit, which may end earlier. A window that cannot be judged is said below.
    if let Ok(window) = usage::plan_window(pool, window_pu).await
        && let Some(week) = window.week_hold()
    {
        return Ok(Some(Wait::WeekWindow(week)));
    }
    if let Some(limit) = usage::limit_hold(pool).await? {
        return Ok(Some(Wait::UsageLimit { until: limit.until }));
    }

    let step = if state == "recorded" {
        "reproduce"
    } else {
        "fix"
    };
    // Dropped uncommitted: that frees the plan window's lock, which `guard` takes.
    let guard = {
        let mut tx = pool.begin().await?;
        usage::guard(&mut tx, window_pu, step).await
    };
    let guard = match guard {
        Ok(guard) => guard,
        Err(e) => {
            return Ok(Some(Wait::Unjudged {
                error: format!("{e:#}"),
            }));
        }
    };
    if guard.held() {
        let window = guard.window;
        let alone = window.held();
        // The reading or the usage limit may have changed since they were asked above.
        let wait = if let Some(week) = window.week_hold() {
            Wait::WeekWindow(week)
        } else if let Some(limit) = window.usage_limit {
            Wait::UsageLimit { until: limit.until }
        } else if window.claude_pct.is_none() {
            match window.unread {
                Some(why) => Wait::UsageUnreadable { why },
                None => Wait::UsageUnknown,
            }
        } else {
            Wait::PlanWindow {
                frees_at: window.frees_at.filter(|_| alone),
            }
        };
        return Ok(Some(wait));
    }

    behind(pool, bug_id, repo_id, &state).await
}

/// What the chosen bug waits for that no plan or limit decides.
async fn behind(pool: &PgPool, bug_id: i64, repo_id: i64, state: &str) -> Result<Option<Wait>> {
    if state == "reproducing" {
        return Ok(Some(Wait::Ci));
    }
    let other: bool = sqlx::query_scalar(
        "select exists (select 1 from step_runs s join bugs b on b.id = s.bug_id \
         where s.status = 'running' and b.repo_id = $1 and b.id <> $2)",
    )
    .bind(repo_id)
    .bind(bug_id)
    .fetch_one(pool)
    .await
    .context("cannot read the runs of the repository")?;
    Ok(other.then_some(Wait::OtherBug))
}
