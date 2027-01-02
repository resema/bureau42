//! One step run: clone, hash, record, run the container, meter it, collect the result.

use crate::deadline::Deadline;
use crate::error::RunnerError;
use crate::permission::PermissionWatch;
use crate::plan_usage;
use crate::rate_limits::RateLimitWatch;
use crate::runtime::{
    ContainerExit, ContainerRuntime, ContainerSpec, RunMode, RunningContainer, Secret, TokenSource,
    container_name,
};
use crate::session::SessionTail;
use crate::spec::{Step, StepSpec};
use crate::trusted::Trusted;
use crate::workspace;
use anyhow::{Context, Result};
use b42_agent::{AgentCli, AgentEvent, ResetClock, SessionRef, StepRequest, Usage};
use b42_store::budget::{self, Price};
use b42_store::usage::{self, window_pu_from_env};
use b42_store::{first, hold, pause};
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct RunRequest {
    pub spec: StepSpec,
    pub repo_url: String,
    pub base_branch: String,
    /// A branch whose head is fetched into the clone as `origin/<branch>` before the step
    /// (the Rebase step merges it in); it is part of the input hash.
    pub merge_branch: Option<String>,
    pub image: String,
    pub runs_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
}

#[derive(Debug)]
pub struct StepOutcome {
    pub run_id: i64,
    /// `succeeded` or `failed`.
    pub status: String,
    /// `budget`, `timeout`, `usage-limit`, `rate-limit`, `agent-error` or None.
    pub exit_reason: Option<String>,
    /// The CLI's own message of its failure (token redacted).
    pub agent_error: Option<String>,
    pub base_sha: String,
    /// Along the first parent, newest first.
    pub commits: Vec<Commit>,
    /// The sha of `merge_branch`, when the request had one.
    pub merge_head: Option<String>,
    pub files_changed: Vec<String>,
    pub usage: Usage,
    pub wall_s: f64,
    pub transcript_path: PathBuf,
    pub work_dir: PathBuf,
    /// The tail of the container's stderr (token redacted).
    pub agent_stderr: String,
    /// See [`StepOutcome::proposal`].
    proposal: Option<String>,
}

impl StepOutcome {
    /// The proposal of a `decide` run, `.b42/decide.json` as the run left it; `None` when
    /// the run's checks refuse it (ADR-0035 point 6).
    pub fn proposal(&self) -> Option<&str> {
        self.proposal.as_deref()
    }
}

/// How long a call that ends a run or cleans up after it may take before it is given up
/// on (#469). ASSUMPTION: 30 s.
const END_GRACE: Duration = Duration::from_secs(30);

/// `kill` or `remove`, given up on after [`END_GRACE`]: false then.
async fn end_call(call: impl Future<Output = Result<()>>) -> Result<bool> {
    match Deadline::new(END_GRACE).bound(call).await {
        Some(done) => done.map(|()| true),
        None => Ok(false),
    }
}

/// Remove by name the container of a run one of whose calls was given up on. A failure does
/// not change how the run ended.
async fn remove_abandoned<R: ContainerRuntime>(runtime: &R, name: &str) {
    match Deadline::new(END_GRACE)
        .bound(runtime.remove_container(name))
        .await
    {
        Some(Ok(())) => {}
        Some(Err(e)) => eprintln!("b42: cannot remove the container {name}: {e:#}"),
        None => eprintln!("b42: removing the container {name} did not answer"),
    }
}

/// Where a `decide` run leaves its proposal, below the working dir.
const PROPOSAL_DIR: &str = ".b42";
const PROPOSAL_FILE: &str = "decide.json";

/// Before a `decide` run: a proposal (or a link in its place) that the branch itself holds
/// must not pass for the run's.
fn clear_proposal(work_dir: &Path) -> Result<()> {
    let dir = work_dir.join(PROPOSAL_DIR);
    if dir.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        std::fs::remove_file(&dir).context("cannot clear the proposal's directory")?;
    }
    match std::fs::remove_file(dir.join(PROPOSAL_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("cannot clear the proposal")
        }
        _ => Ok(()),
    }
}

/// The proposal as the run left it: a plain file in a plain directory, never a link.
fn read_proposal(work_dir: &Path) -> Option<String> {
    let dir = work_dir.join(PROPOSAL_DIR);
    let file = dir.join(PROPOSAL_FILE);
    let plain = dir.symlink_metadata().ok()?.is_dir() && file.symlink_metadata().ok()?.is_file();
    plain.then(|| std::fs::read_to_string(file).ok()).flatten()
}

/// The default runs dir: `$B42_RUNS_DIR` or `~/.local/share/bureau42/runs`.
pub fn default_runs_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("B42_RUNS_DIR") {
        return d.into();
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(".local/share/bureau42/runs")
}

fn run_unique_error(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|d| d.code().as_deref() == Some("23505"))
}

fn id_cmd(flag: &str) -> Result<String> {
    let out = std::process::Command::new("id")
        .arg(flag)
        .output()
        .context("cannot run id")?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The id and typed text of the latest run of the same step for the same owner, when the owner
/// typed into it (SYS-9 A). Only the latest run counts: once a later run took the text in, a
/// further rerun has no new input from it.
async fn typed_text_of_last_run(pool: &PgPool, spec: &StepSpec) -> Result<Option<(i64, String)>> {
    let (owner_col, owner_id) = match spec.feature_id {
        Some(f) => ("feature_id", f),
        None => ("bug_id", spec.bug_id),
    };
    let row: Option<(i64, Option<String>)> = sqlx::query_as(&format!(
        "select id, typed_text from step_runs where {owner_col} = $1 and step = $2 and story_id is not distinct from $3 \
         and (coalesce(exit_reason, '') not in ('usage-limit', 'rate-limit') \
              or trim(coalesce(typed_text, '')) <> '') \
         order by id desc limit 1"
    ))
    .bind(owner_id)
    .bind(spec.step.as_str())
    .bind(&spec.story_id)
    .fetch_optional(pool)
    .await
    .context("cannot read the last run of the step")?;
    Ok(row.and_then(|(id, t)| t.filter(|t| !t.trim().is_empty()).map(|t| (id, t))))
}

/// Run one step. Order matters: clone, hash, insert the `step_runs` row (a duplicate input
/// is refused here, before any token read or container), then run and meter.
pub async fn run_step<R: ContainerRuntime, T: TokenSource>(
    pool: &PgPool,
    runtime: &R,
    tokens: &T,
    agent: &dyn AgentCli,
    req: &RunRequest,
) -> Result<StepOutcome> {
    run_step_with_window(pool, runtime, tokens, agent, req, window_pu_from_env()?).await
}

/// The refusal of a run the usage guard holds.
pub fn refused(g: usage::Guard) -> anyhow::Error {
    let week = g.window.week_hold();
    // #233: the seven day window is named also beside a hit usage limit: it may end later.
    if week.is_none()
        && let Some(hold) = g.window.usage_limit
    {
        return RunnerError::UsageLimit(hold).into();
    }
    RunnerError::UsageGuard {
        used_pu: g.window.used_pu,
        window_pu: g.window.window_pu,
        share: g.window.share(),
        unread: g.window.unread,
        basis: g.window.source,
        reserved: g.reserved,
        limit: g.window.limit,
        frees_at: g.window.frees_at,
        week,
    }
    .into()
}

/// Refuse the run while a deploy holds new steps (SYS-64) or bureau42 is paused (SYS-171).
async fn refuse_stopped(conn: &mut PgConnection) -> Result<()> {
    if let Some(sha) = hold::held(&mut *conn).await? {
        return Err(RunnerError::Held { sha }.into());
    }
    if let Some(p) = pause::current(&mut *conn).await? {
        return Err(RunnerError::Paused(p.text()).into());
    }
    Ok(())
}

/// Refuse the run while a bug put first holds other runs (F188, ADR-0043). True when it is
/// that bug's own reproduce or fix run: recording it ends the choice. `waiting` is the bug put
/// first whose own step could not start now: it holds nothing (#190).
async fn judge_first(
    conn: &mut PgConnection,
    spec: &StepSpec,
    waiting: Option<i64>,
) -> Result<bool> {
    let Some(chosen) = first::read(&mut *conn).await? else {
        return Ok(false);
    };
    // A feature's run carries the feature's id in `bug_id`: it is never the chosen bug's.
    if spec.feature_id.is_none()
        && spec.bug_id == chosen.bug_id
        && matches!(spec.step.as_str(), "reproduce" | "fix")
    {
        return Ok(true);
    }
    if waiting == Some(chosen.bug_id) {
        return Ok(false);
    }
    let held = match spec.feature_id {
        Some(_) => first::holds(&mut *conn).await?,
        None => first::holds_bugs(&mut *conn).await?,
    };
    if held {
        return Err(RunnerError::BugFirst {
            repo: chosen.repo,
            issue: chosen.issue,
        }
        .into());
    }
    Ok(false)
}

/// The budget's judgment of a run billed per token, under the run's agent's budget keys. It
/// takes the plan window's lock, which `conn`'s transaction keeps.
async fn judge_budget(
    conn: &mut PgConnection,
    agent: &dyn AgentCli,
    spec: &StepSpec,
) -> Result<budget::Judgment> {
    // An empty model is the CLI's own default: it has no price.
    let model = Some(spec.model.as_str()).filter(|m| !m.is_empty());
    budget::judge_billed(conn, agent.id().0, spec.step.as_str(), model).await
}

/// Whether the step has a run for this owner: only then can the same input already be there.
async fn ran_before(pool: &PgPool, spec: &StepSpec) -> Result<bool> {
    let (owner_col, owner_id) = match spec.feature_id {
        Some(f) => ("feature_id", f),
        None => ("bug_id", spec.bug_id),
    };
    sqlx::query_scalar(&format!(
        "select exists (select 1 from step_runs where {owner_col} = $1 and step = $2)"
    ))
    .bind(owner_id)
    .bind(spec.step.as_str())
    .fetch_one(pool)
    .await
    .context("cannot read the runs of the step")
}

/// The run that already has this input, if one does (SYS-9).
async fn same_input(
    conn: &mut PgConnection,
    owner_col: &str,
    owner_id: Option<i64>,
    step: Step,
    hash: &str,
) -> Result<Option<i64>> {
    sqlx::query_scalar(&format!(
        "select id from step_runs where {owner_col} = $1 and step = $2 and input_hash = $3 \
         and coalesce(exit_reason, '') not in ('usage-limit', 'rate-limit')"
    ))
    .bind(owner_id)
    .bind(step.as_str())
    .bind(hash)
    .fetch_optional(conn)
    .await
    .context("cannot read the runs with this input")
}

/// The dollars of the tokens a run reported; `None` when it reported none or is not billed.
fn spent_usd(price: Option<Price>, usage: &Usage) -> Option<f64> {
    price.filter(|_| usage.total_tokens() > 0).map(|p| {
        p.cost(
            usage.input + usage.cache_write,
            usage.cache_read,
            usage.output,
        )
    })
}

/// `run_step` with the plan window size given (SYS-38). A CLI billed per token asks only its
/// budget, not the plan window ([`RunnerError::Budget`], SYS-120); for the others, with no
/// current reading of the plan usage it is read first ([`plan_usage::refresh`]). A window that the runs in flight and this
/// one would take to its limit (85 % by default) or more, or one that cannot be read, refuses
/// the run with [`RunnerError::UsageGuard`] ([`usage::guard`]): before anything is cloned, and
/// again, atomically, when the run is recorded. Runs already in flight are not touched.
pub async fn run_step_with_window<R: ContainerRuntime, T: TokenSource>(
    pool: &PgPool,
    runtime: &R,
    tokens: &T,
    agent: &dyn AgentCli,
    req: &RunRequest,
    window_pu: f64,
) -> Result<StepOutcome> {
    run_judged(pool, runtime, tokens, agent, req, window_pu, None).await
}

/// [`run_step`], told which bug put first could not start its own step now: that bug holds no
/// run (#190, F188). The caller asks before this, outside the plan window's lock.
pub async fn run_step_past<R: ContainerRuntime, T: TokenSource>(
    pool: &PgPool,
    runtime: &R,
    tokens: &T,
    agent: &dyn AgentCli,
    req: &RunRequest,
    waiting_first: Option<i64>,
) -> Result<StepOutcome> {
    let window_pu = window_pu_from_env()?;
    run_judged(pool, runtime, tokens, agent, req, window_pu, waiting_first).await
}

async fn run_judged<R: ContainerRuntime, T: TokenSource>(
    pool: &PgPool,
    runtime: &R,
    tokens: &T,
    agent: &dyn AgentCli,
    req: &RunRequest,
    window_pu: f64,
    waiting_first: Option<i64>,
) -> Result<StepOutcome> {
    // Before anything reads them: the budget's judgment, the input hash and the run's row.
    let mut req = RunRequest {
        spec: req.spec.clone(),
        repo_url: req.repo_url.clone(),
        base_branch: req.base_branch.clone(),
        merge_branch: req.merge_branch.clone(),
        image: req.image.clone(),
        runs_dir: req.runs_dir.clone(),
    };
    let (model, effort) = agent.defaults();
    if req.spec.model.is_empty() {
        req.spec.model = model.into();
    }
    if req.spec.effort.is_empty() {
        req.spec.effort = effort.into();
    }
    let step = req.spec.step.as_str();
    refuse_stopped(&mut *pool.acquire().await?).await?;
    judge_first(&mut *pool.acquire().await?, &req.spec, waiting_first).await?;
    let window = agent.run_window();
    let billed = window.is_none() && agent.capabilities().billed_per_token;
    if billed {
        let mut tx = pool.begin().await?;
        let early = judge_budget(&mut tx, agent, &req.spec).await?;
        tx.rollback().await?;
        // A step that ran before may have this very input: the clone tells, and that refusal
        // comes before the budget's.
        if let budget::Judgment::Wait(why) = early
            && !ran_before(pool, &req.spec).await?
        {
            return Err(RunnerError::Budget(why).into());
        }
    } else if let Some(limit) = window {
        if let Some(why) = usage::judge_runs(&mut *pool.begin().await?, agent.id().0, limit).await?
        {
            return Err(RunnerError::Budget(why).into());
        }
    } else {
        plan_usage::refresh(pool, agent).await?;
        let early = usage::guard(&mut *pool.begin().await?, window_pu, step).await?;
        if early.held() {
            return Err(refused(early));
        }
    }
    // SYS-9 A: what the owner typed into the latest run of this step is part of this run's
    // input. It goes into the prompt, so the input hash differs from the earlier run's.
    // The deciding run takes no typed input (ADR-0036).
    let decide = req.spec.step == Step::Decide;
    let typed = if decide {
        None
    } else {
        typed_text_of_last_run(pool, &req.spec).await?
    };
    if let Some((id, text)) = typed {
        req.spec.prompt = format!(
            "{}\n\nWhat the owner typed into run {id}:\n{text}",
            req.spec.prompt
        );
    }
    let req = &req;
    let spec = &req.spec;
    std::fs::create_dir_all(&req.runs_dir).context("cannot create the runs dir")?;
    let staging = req.runs_dir.join(format!(
        ".staging-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let base_sha = match workspace::prepare(&req.repo_url, &req.base_branch, &staging.join("work"))
    {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let merge_head = match &req.merge_branch {
        Some(b) => match workspace::fetch_merge_head(&req.repo_url, &staging.join("work"), b) {
            Ok(s) => Some(s),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
        },
        None => None,
    };
    // The merged-in head is an input too: the same branch head merged into a moved main is
    // new work.
    let hash = spec.input_hash(&match &merge_head {
        Some(m) => format!("{base_sha}+{m}"),
        None => base_sha.clone(),
    });

    // A run belongs to a feature (Shape) or to a bug; each has its own column. A `decide`
    // run belongs to neither.
    let (owner_col, owner_id) = match spec.feature_id {
        _ if decide => ("bug_id", None),
        Some(f) => ("feature_id", Some(f)),
        None => ("bug_id", Some(spec.bug_id)),
    };
    // The mode is decided here, once, and stored with the run (ADR-0069). `decide` is
    // headless whatever the spec says (ADR-0036), as is a CLI with no live chat.
    let caps = agent.capabilities();
    let interactive = !decide && spec.mode == RunMode::Interactive && caps.interactive;
    let mode = if interactive {
        RunMode::Interactive
    } else {
        RunMode::Headless
    };
    // A session id is chosen only for a CLI that takes one; another reports its own.
    let session_id: Option<String> = if interactive && caps.chooses_session_id {
        Some(
            sqlx::query_scalar("select gen_random_uuid()::text")
                .fetch_one(pool)
                .await?,
        )
    } else {
        None
    };
    // The row is the run's reservation: judged and written in one transaction.
    let mut tx = pool.begin().await?;
    // The budget or the guard, for a billed or another CLI. A billed run gets its price and
    // the spend expected of it.
    let room: Result<Option<(Price, f64)>> = if billed {
        match judge_budget(&mut tx, agent, spec).await {
            Ok(budget::Judgment::Start {
                price,
                expected_usd,
            }) => Ok(Some((price, expected_usd))),
            Ok(budget::Judgment::Wait(why)) => {
                match same_input(&mut tx, owner_col, owner_id, spec.step, &hash).await {
                    Ok(Some(existing)) => Err(RunnerError::SameInput {
                        existing,
                        bug: owner_id.unwrap_or_default(),
                        step: spec.step.as_str().to_owned(),
                    }
                    .into()),
                    Ok(None) => Err(RunnerError::Budget(why).into()),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        }
    } else if let Some(limit) = window {
        match usage::judge_runs(&mut tx, agent.id().0, limit).await {
            Ok(None) => Ok(None),
            Ok(Some(why)) => Err(RunnerError::Budget(why).into()),
            Err(e) => Err(e),
        }
    } else {
        match usage::guard(&mut tx, window_pu, step).await {
            Ok(g) if !g.held() => Ok(None),
            Ok(g) => Err(refused(g)),
            Err(e) => Err(e),
        }
    };
    // Both take the lock a deploy sets its hold under, a pause is set under, and
    // `first::choose` its choice: read all after it.
    let guard = match room {
        Ok(room) => match refuse_stopped(&mut tx).await {
            Ok(()) => judge_first(&mut tx, spec, waiting_first)
                .await
                .map(|ends| (ends, room)),
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    };
    let (ends_choice, room) = match guard {
        Ok(judged) => judged,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let price = room.map(|(price, _)| price);
    let inserted: Result<i64, sqlx::Error> = sqlx::query_scalar(&format!(
        "insert into step_runs \
             ({owner_col}, step, input_hash, status, model, session_id, story_id, agent, \
              cost_usd, cost_estimated, counted_plan, interactive) \
         values ($1, $2, $3, 'running', $4, $5, $6, $7, $8, $9, $10, $11) returning id"
    ))
    .bind(owner_id)
    .bind(spec.step.as_str())
    .bind(&hash)
    .bind(&spec.model)
    .bind(&session_id)
    .bind(&spec.story_id)
    .bind(agent.id().0)
    .bind(room.map(|(_, expected)| expected))
    .bind(price.is_some())
    .bind(window.is_some())
    .bind(interactive)
    .fetch_one(&mut *tx)
    .await;
    let inserted = match inserted {
        Ok(id) => {
            // In the reservation's transaction: the run is recorded and the choice gone, or
            // neither.
            if ends_choice && let Err(e) = first::delete(&mut *tx).await {
                let _ = tx.rollback().await;
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
            tx.commit().await.map(|()| id)
        }
        Err(e) => {
            // Give the lock and the aborted transaction back before reading on.
            let _ = tx.rollback().await;
            Err(e)
        }
    };
    let run_id = match inserted {
        Ok(id) => id,
        Err(e) if run_unique_error(&e) => {
            // SYS-9 A: a typed-into run counts as new input because the text the owner typed is
            // added to the next run's prompt above, so its hash differs and it is not refused.
            // A run with nothing typed has the same input and is refused here.
            let _ = std::fs::remove_dir_all(&staging);
            let existing = same_input(
                &mut *pool.acquire().await?,
                owner_col,
                owner_id,
                spec.step,
                &hash,
            )
            .await?
            .context("the run with the same input is gone")?;
            return Err(RunnerError::SameInput {
                existing,
                // Never null here: the unique indexes leave ownerless runs out.
                bug: owner_id.unwrap_or_default(),
                step: spec.step.as_str().to_owned(),
            }
            .into());
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e).context("cannot record the step run");
        }
    };

    let run_dir = req.runs_dir.join(run_id.to_string());
    let mut token: Option<Secret> = None;
    let mut started = false;
    let mut used = Usage::default();
    let res = execute(
        pool,
        runtime,
        tokens,
        agent,
        req,
        run_id,
        &base_sha,
        merge_head,
        &staging,
        &run_dir,
        mode,
        session_id.as_deref(),
        &mut token,
        &mut started,
        price,
        &mut used,
    )
    .await;
    match res {
        Ok(o) => Ok(o),
        Err(e) => {
            let msg = redact(&format!("{e:#}"), token.as_ref());
            if started {
                let _ = sqlx::query(
                    "update step_runs set status = 'failed', exit_reason = 'infra', \
                     ended_at = now(), cost_usd = coalesce($2, cost_usd), \
                     cost_estimated = cost_estimated and $2::float8 is null where id = $1",
                )
                .bind(run_id)
                .bind(spent_usd(price, &used))
                .execute(pool)
                .await;
            } else {
                // The input never ran: do not let it block a retry (SYS-9).
                let _ = sqlx::query("delete from step_runs where id = $1")
                    .bind(run_id)
                    .execute(pool)
                    .await;
                let _ = std::fs::remove_dir_all(&staging);
                let _ = std::fs::remove_dir_all(&run_dir);
            }
            Err(anyhow::anyhow!("{msg}"))
        }
    }
}

/// Store the session id the CLI reported, unless the run has one.
async fn record_session(pool: &PgPool, run_id: i64, id: &str) -> Result<()> {
    sqlx::query("update step_runs set session_id = $2 where id = $1 and session_id is null")
        .bind(run_id)
        .bind(id)
        .execute(pool)
        .await
        .context("cannot record the session id")?;
    Ok(())
}

fn redact(text: &str, token: Option<&Secret>) -> String {
    token.map_or_else(|| text.to_owned(), |t| t.redact(text))
}

#[allow(clippy::too_many_arguments)]
async fn execute<R: ContainerRuntime, T: TokenSource>(
    pool: &PgPool,
    runtime: &R,
    tokens: &T,
    agent: &dyn AgentCli,
    req: &RunRequest,
    run_id: i64,
    base_sha: &str,
    merge_head: Option<String>,
    staging: &Path,
    run_dir: &Path,
    // The run's stored mode.
    mode: RunMode,
    session_id: Option<&str>,
    token_out: &mut Option<Secret>,
    started: &mut bool,
    // The price of a billed run, read when it started.
    price: Option<Price>,
    // Kept by the caller too: a run that breaks off has still cost its tokens.
    usage: &mut Usage,
) -> Result<StepOutcome> {
    let spec = &req.spec;
    std::fs::rename(staging, run_dir).context("cannot move the workspace into the run dir")?;
    let work_dir = run_dir.join("work");
    let context_dir = run_dir.join("context");
    let home_dir = run_dir.join("home");
    std::fs::create_dir_all(&context_dir)?;
    for (name, content) in &spec.pack {
        anyhow::ensure!(
            !name.is_empty() && !name.contains('/') && name != "." && name != "..",
            "bad context file name '{name}'"
        );
        std::fs::write(context_dir.join(name), content)?;
    }
    // What the CLI needs in its home (config, hook and status line scripts) is the adapter's.
    let session = session_id.map(|s| SessionRef(s.to_owned()));
    let request = StepRequest {
        prompt: spec.full_prompt(),
        model: spec.model.clone(),
        effort: spec.effort.clone(),
        session: session.clone(),
    };
    let decide = spec.step == Step::Decide;
    let launch = if decide {
        clear_proposal(&work_dir)?;
        // Restricted: the repository's `allow` is not added.
        agent.restricted_launch(&request)?
    } else {
        let mut launch = agent.launch(&request, mode)?;
        agent.allow_tools(&mut launch.command, &spec.allow);
        launch
    };
    launch.install(&home_dir)?;

    let token = match agent.run_login()? {
        Some(login) => Secret::new(login),
        None => tokens.token()?,
    };
    let forms = agent.login_forms(token.expose());
    let token = token.with_forms(forms);
    *token_out = Some(token.clone());
    let container = ContainerSpec {
        name: container_name(run_id),
        image: req.image.clone(),
        work_dir: work_dir.clone(),
        context_dir,
        home_dir: home_dir.clone(),
        command: launch.command,
        token: token.clone(),
        token_env: agent.credential().env.to_owned(),
        user: format!("{}:{}", id_cmd("-u")?, id_cmd("-g")?),
        session_id: session_id.map(str::to_owned),
    };

    let transcript_path = run_dir.join("transcript.jsonl");
    let mut transcript = std::fs::File::create(&transcript_path)?;
    let t0 = Instant::now();
    // The step limit counts from here, the start included (#469).
    let deadline = Deadline::new(spec.wall_timeout);
    let Some(running) = deadline.bound(runtime.start_in(&container, mode)).await else {
        // The container may still come up.
        remove_abandoned(runtime, &container.name).await;
        anyhow::bail!(
            "the step limit of {:?} passed while the container was starting: \
             the container runtime did not answer",
            spec.wall_timeout
        );
    };
    let mut running = running?;
    *started = true;
    // A call to the container was given up on: it is removed by name.
    let mut abandoned = false;

    let mut decoder = agent.decoder();
    let mut reason: Option<&str> = None;
    let mut stopped_idle = false;
    // `decide` only: the first output line showed the restriction.
    let mut restriction_kept = false;
    // Set when the CLI said the usage limit is hit; inside, the reset time it named.
    let mut limit: Option<Option<ResetClock>> = None;
    if mode == RunMode::Interactive {
        // Interactive: tail the session JSONL; the run is over when the last turn ended, no
        // background command runs (#168) and nothing new arrived for the grace (a typed line
        // resets it), or the container exited.
        let mut tail = SessionTail::new(agent, &home_dir, session);
        let mut turn_ended = false;
        let mut typed_text: Vec<String> = Vec::new();
        let mut background: HashSet<String> = HashSet::new();
        let mut last_new = Instant::now();
        let poll =
            (spec.idle_grace / 4).clamp(Duration::from_millis(10), Duration::from_millis(500));
        let mut over = false;
        let caps = agent.capabilities();
        let mut perms = caps
            .permission_prompts
            .then(|| PermissionWatch::new(agent, run_id, &home_dir));
        let mut rates = agent
            .plan_reading_file()
            .filter(|_| caps.usage_readings)
            .map(|f| RateLimitWatch::new(run_id, &home_dir, f));
        'run: loop {
            tokio::select! {
                biased;
                () = deadline.passed() => {
                    abandoned |= !end_call(running.kill()).await?;
                    reason = Some("timeout");
                    break;
                }
                () = tokio::time::sleep(poll) => {}
            }
            let Some(alive) = deadline.bound(running.is_running()).await else {
                abandoned = true;
                reason = Some("timeout");
                break;
            };
            let alive = alive?;
            if let Some(p) = &mut perms {
                p.poll(pool).await?;
            }
            // A reading is a side channel: a failed write must not fail the run.
            if let Some(r) = &mut rates {
                let _ = r.poll(pool).await;
            }
            for l in tail.poll().context("cannot read the session file")? {
                writeln!(transcript, "{}", token.redact(&l))?;
                last_new = Instant::now();
                let typed_before = typed_text.len();
                // The line as written: redacting first can break it. What is kept of an
                // event's text is redacted below.
                for ev in decoder.feed(&l) {
                    match ev {
                        AgentEvent::Usage(u) => usage.add(&u),
                        AgentEvent::TurnEnded => turn_ended = true,
                        AgentEvent::TurnResumed => turn_ended = false,
                        AgentEvent::UserText(t) => typed_text.push(token.redact(&t)),
                        // The first message names the time; a second one must not undo it.
                        AgentEvent::UsageLimit(reset) => {
                            limit.get_or_insert(reset);
                        }
                        AgentEvent::BackgroundStarted(id) => {
                            background.insert(id);
                        }
                        AgentEvent::BackgroundEnded(id) => {
                            background.remove(&id);
                        }
                        AgentEvent::Session(id) => {
                            record_session(pool, run_id, &token.redact(&id)).await?;
                        }
                    }
                }
                if typed_text.len() != typed_before {
                    // The text is stored with the mark, so it survives a daemon restart.
                    sqlx::query(
                        "update step_runs set typed_into = true, typed_text = $2 where id = $1",
                    )
                    .bind(run_id)
                    .bind(typed_text.join("\n"))
                    .execute(pool)
                    .await
                    .context("cannot mark the run as typed into")?;
                }
                // Claude Code would wait for the reset until the step limit (#159).
                if limit.is_some() {
                    abandoned |= !end_call(running.kill()).await?;
                    reason = Some("usage-limit");
                    break 'run;
                }
                if usage.total_tokens() > spec.budget_tokens {
                    abandoned |= !end_call(running.kill()).await?;
                    reason = Some("budget");
                    break 'run;
                }
            }
            if over || !alive {
                break;
            }
            if turn_ended && background.is_empty() && last_new.elapsed() >= spec.idle_grace {
                let ends_by = deadline.at_least(END_GRACE);
                let Some(stopped) = ends_by.bound(running.stop()).await else {
                    abandoned = true;
                    reason = Some("timeout");
                    break;
                };
                stopped?;
                stopped_idle = true;
                // One more pass picks up what was written while it stopped.
                over = true;
            }
        }
        if let Some(p) = &mut perms {
            p.finish(pool).await?;
        }
        if let Some(r) = &mut rates {
            let _ = r.poll(pool).await;
        }
    } else {
        let mut first_line = true;
        loop {
            tokio::select! {
                biased;
                () = deadline.passed() => {
                    abandoned |= !end_call(running.kill()).await?;
                    reason = Some("timeout");
                    break;
                }
                line = running.next_line() => match line? {
                    None => break,
                    Some(l) => {
                        writeln!(transcript, "{}", token.redact(&l))?;
                        if std::mem::take(&mut first_line) {
                            restriction_kept = decide && agent.restricted_start_ok(&l);
                        }
                        for ev in decoder.feed(&l) {
                            match ev {
                                AgentEvent::Usage(u) => usage.add(&u),
                                AgentEvent::UsageLimit(reset) => {
                                    limit.get_or_insert(reset);
                                }
                                AgentEvent::Session(id) => {
                                    record_session(pool, run_id, &token.redact(&id)).await?;
                                }
                                _ => {}
                            }
                        }
                        if limit.is_some() {
                            abandoned |= !end_call(running.kill()).await?;
                            reason = Some("usage-limit");
                            break;
                        }
                        if usage.total_tokens() > spec.budget_tokens {
                            abandoned |= !end_call(running.kill()).await?;
                            reason = Some("budget");
                            break;
                        }
                    }
                }
            }
        }
    }
    transcript.flush()?;
    if abandoned {
        remove_abandoned(runtime, &container.name).await;
    }
    // A run that ended by itself has until its step limit to report its exit.
    let ends_by = match reason {
        Some(_) => Deadline::new(END_GRACE),
        None => deadline.at_least(END_GRACE),
    };
    let (exit, waited) = match ends_by.bound(running.wait()).await {
        Some(exit) => (exit?, true),
        None => {
            reason.get_or_insert("timeout");
            let unknown = ContainerExit {
                code: -1,
                stderr_tail: String::new(),
            };
            (unknown, false)
        }
    };
    let removed = matches!(end_call(running.remove()).await, Ok(true));
    if !waited || !removed {
        remove_abandoned(runtime, &container.name).await;
    }
    let wall_s = t0.elapsed().as_secs_f64();
    // A container we stopped after the idle grace exits non-zero (SIGTERM); that is not an error.
    if reason.is_none() && exit.code != 0 && !stopped_idle {
        reason = Some("agent-error");
    }
    let failure = decoder.failure();
    // #403: such a limit frees in seconds, so the run is no failure: the step waits.
    if reason == Some("agent-error") && failure.as_ref().is_some_and(|f| f.rate_limited) {
        reason = Some("rate-limit");
    }
    let agent_error = failure.map(|f| token.redact(&f.message));
    // #403: a run that broke off has not reported its tokens; the CLI may have kept them.
    if reason.is_some()
        && let Some(kept) = decoder.session_usage(&home_dir)
        && kept.total_tokens() > usage.total_tokens()
    {
        *usage = kept;
    }
    let agent_stderr = token.redact(&exit.stderr_tail);
    let status = if reason.is_some() {
        "failed"
    } else {
        "succeeded"
    };

    let range = format!("{base_sha}..HEAD");
    // The agent had the clone: read its result from a repository of our own (SYS-61).
    let repo = Trusted::of(&work_dir)?;
    let commits = repo
        .git(&["log", "--first-parent", "--format=%H%x09%s", &range])?
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(sha, subject)| Commit {
            sha: sha.to_owned(),
            subject: subject.to_owned(),
        })
        .collect();
    let files_changed = repo
        .git(&["diff", "--name-only", base_sha, "HEAD"])?
        .lines()
        .map(str::to_owned)
        .collect();

    // Before the reason below, which makes the hold visible to the guard.
    if let Some(Some(r)) = &limit {
        usage::record_limit_reset(pool, run_id, r.hour, r.minute, &r.zone, r.window_hours).await?;
    }
    sqlx::query(
        "update step_runs set status = $2, exit_reason = $3, transcript_path = $4, \
         tokens_in = $5, tokens_out = $6, cache_read = $7, cache_write = $8, \
         plan_usage = $9, wall_s = $10, ended_at = now(), cost_usd = coalesce($11, cost_usd), \
         cost_estimated = cost_estimated and $11::float8 is null where id = $1",
    )
    .bind(run_id)
    .bind(status)
    .bind(reason)
    .bind(transcript_path.display().to_string())
    .bind(usage.input as i64)
    .bind(usage.output as i64)
    .bind(usage.cache_read as i64)
    .bind(usage.cache_write as i64)
    .bind(usage.plan_usage)
    .bind(wall_s)
    .bind(spent_usd(price, usage))
    .execute(pool)
    .await
    .context("cannot update the step run")?;

    // Fail closed (ADR-0035 points 5 and 6): a failed run, a first line that does not show
    // the restriction, or a proposal holding the token gives none.
    let proposal = (restriction_kept && reason.is_none())
        .then(|| read_proposal(&work_dir))
        .flatten()
        .filter(|p| token.redact(p) == **p);

    Ok(StepOutcome {
        proposal,
        run_id,
        status: status.to_owned(),
        exit_reason: reason.map(str::to_owned),
        agent_error,
        base_sha: base_sha.to_owned(),
        commits,
        merge_head,
        files_changed,
        usage: usage.clone(),
        wall_s,
        transcript_path,
        work_dir,
        agent_stderr,
    })
}
