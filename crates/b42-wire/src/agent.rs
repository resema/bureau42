//! `StepRunner` over `b42_runner::run_step`.

use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_agent::AgentCli;
use b42_bug::policy::Policy;
use b42_bug::ports as p;
use b42_runner::runtime::{ContainerRuntime, DockerCli, Keychain, TokenSource};
use b42_runner::trusted::Trusted;
use b42_runner::{RunRequest, RunnerError, StepSpec, run_step_past, workspace};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const BUDGET_ENV: &str = "B42_STEP_BUDGET_TOKENS";
pub const TIMEOUT_ENV: &str = "B42_STEP_TIMEOUT_S";
pub const IMAGE_ENV: &str = "B42_AGENT_IMAGE";

pub struct AgentRunner<R, T> {
    pub pool: PgPool,
    pub runtime: R,
    pub tokens: T,
    pub agent: Arc<dyn AgentCli>,
    pub image: String,
    pub runs_dir: PathBuf,
    pub budget_tokens: u64,
    pub timeout: Duration,
    /// Clone URL is `<git_base>/<owner/name>.git`.
    pub git_base: String,
}

fn env_u64(key: &str, default: u64) -> Result<u64> {
    match std::env::var(key) {
        Ok(v) => v
            .trim()
            .parse()
            .with_context(|| format!("{key} must be a whole number, got {v:?}")),
        Err(_) => Ok(default),
    }
}

impl AgentRunner<DockerCli, Keychain> {
    /// Docker and the Keychain item of `agent`; budget and timeout from the environment, the
    /// budget else from `step_budget_tokens` of the settings file.
    pub fn from_env(pool: PgPool, agent: Arc<dyn AgentCli>) -> Result<Self> {
        Ok(AgentRunner {
            pool,
            runtime: DockerCli,
            tokens: Keychain::new(&agent.credential()),
            agent,
            image: std::env::var(IMAGE_ENV).unwrap_or_else(|_| "b42-agent:dev".into()),
            runs_dir: b42_runner::runner::default_runs_dir(),
            budget_tokens: env_u64(
                BUDGET_ENV,
                b42_store::settings::step_budget_tokens()?.unwrap_or(5_000_000),
            )?,
            timeout: Duration::from_secs(env_u64(TIMEOUT_ENV, 1200)?),
            git_base: "https://github.com".into(),
        })
    }
}

pub(crate) fn spec_step(s: p::Step) -> b42_runner::Step {
    match s {
        p::Step::Reproduce => b42_runner::Step::Reproduce,
        p::Step::Fix => b42_runner::Step::Fix,
        p::Step::Shape => b42_runner::Step::Shape,
        p::Step::Design => b42_runner::Step::Design,
        p::Step::Cut => b42_runner::Step::Cut,
        p::Step::Rebase => b42_runner::Step::Rebase,
        p::Step::Check => b42_runner::Step::Check,
        p::Step::Test => b42_runner::Step::Test,
        p::Step::Build => b42_runner::Step::Build,
        p::Step::Resolve => b42_runner::Step::Resolve,
        p::Step::Accept => b42_runner::Step::Accept,
    }
}

/// `bureau42.toml` as the default branch has it, from a clone of its own: the step's work folder
/// and branch are the agent's to write, and they must not choose its image or tools.
fn default_policy(repo_url: &str, branch: &str) -> Result<Policy> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("repo");
    workspace::prepare(repo_url, branch, &dir)?;
    let toml = match workspace::git(&dir, &["ls-tree", "HEAD", "--", "bureau42.toml"])? {
        s if s.is_empty() => None,
        _ => Some(workspace::git(&dir, &["show", "HEAD:bureau42.toml"])?),
    };
    Policy::from_toml(toml.as_deref())
}

/// The files, the added lines and the removed lines.
type Shown = (
    Vec<String>,
    BTreeMap<String, Vec<String>>,
    BTreeMap<String, Vec<String>>,
);

/// The files, the added and the removed lines of `git show --format= --unified=0` (see
/// `CommitInfo`). A last line that only gains its missing newline is not removed.
pub fn parse_show(text: &str) -> Shown {
    let mut files = Vec::new();
    let mut added: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut removed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut cur: Option<String> = None;
    let mut in_hunk = false;
    // The removed line that had no newline at the end of the file.
    let mut unterminated: Option<String> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            // `a/<path> b/<path>`
            let path = rest.rsplit_once(" b/").map_or(rest, |(_, b)| b).to_owned();
            files.push(path.clone());
            added.entry(path.clone()).or_default();
            cur = Some(path);
            in_hunk = false;
            unterminated = None;
        } else if line.starts_with("@@") {
            in_hunk = true;
        } else if !in_hunk {
            if let Some(old) = line.strip_prefix("rename from ") {
                removed.entry(old.to_owned()).or_default();
            }
        } else if let Some(f) = &cur {
            if let Some(l) = line.strip_prefix('+') {
                added.entry(f.clone()).or_default().push(l.to_owned());
                if unterminated.take_if(|u| u == l).is_some()
                    && let Some(r) = removed.get_mut(f)
                {
                    r.pop();
                    if r.is_empty() {
                        removed.remove(f);
                    }
                }
            } else if let Some(l) = line.strip_prefix('-') {
                removed.entry(f.clone()).or_default().push(l.to_owned());
            } else if line.starts_with('\\') {
                unterminated = removed.get(f).and_then(|r| r.last().cloned());
            }
        }
    }
    (files, added, removed)
}

fn run(repo: &Trusted, args: &[&str]) -> Result<String> {
    let out = repo
        .command()
        .args(args)
        .output()
        .context("cannot run git")?;
    anyhow::ensure!(
        out.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Plain text, whatever drivers attributes name.
const PLAIN: [&str; 2] = ["--no-ext-diff", "--no-textconv"];

fn git_show(repo: &Trusted, sha: &str) -> Result<String> {
    let [a, b] = PLAIN;
    run(repo, &["show", a, b, "--format=", "--unified=0", sha])
}

/// The parent shas of `sha`.
fn parents(repo: &Trusted, sha: &str) -> Result<Vec<String>> {
    Ok(run(repo, &["rev-list", "--parents", "-n", "1", sha])?
        .split_whitespace()
        .skip(1)
        .map(str::to_owned)
        .collect())
}

/// The files and added lines of the diff from `from` to `to`.
fn git_diff(repo: &Trusted, from: &str, to: &str) -> Result<String> {
    let [a, b] = PLAIN;
    run(repo, &["diff", a, b, "--unified=0", from, to])
}

/// The runner's commits (newest first) as the lane wants them (oldest first).
///
/// For a merge commit `git show` would give only the combined diff (what differs from every
/// parent), which is empty for a clean merge. There `files`, `added` and `removed` are the diff against
/// the second parent, the branch that was merged in: what the merge leaves different from it.
pub fn commit_infos(dir: &Path, commits: &[b42_runner::Commit]) -> Result<Vec<p::CommitInfo>> {
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    // `dir` is the agent's clone (SYS-61).
    let repo = Trusted::of(dir)?;
    commits
        .iter()
        .rev()
        .map(|c| {
            let parents = parents(&repo, &c.sha)?;
            let text = match parents.get(1) {
                Some(second) => git_diff(&repo, second, &c.sha)?,
                None => git_show(&repo, &c.sha)?,
            };
            let (files, added, removed) = parse_show(&text);
            Ok(p::CommitInfo {
                sha: c.sha.clone(),
                message: c.subject.clone(),
                files,
                added,
                removed,
                parents,
            })
        })
        .collect()
}

/// How many other runs overlapped the ended run `run_id`, and for how many seconds of it at
/// least one of them ran. A row that never got an end counts only while it is `running`.
async fn beside(pool: &PgPool, run_id: i64) -> sqlx::Result<(i64, f64)> {
    sqlx::query_as(
        "with me as ( \
             select id, tstzrange(started_at, ended_at) as span from step_runs where id = $1 \
         ), others as ( \
             select tstzrange(s.started_at, coalesce(s.ended_at, \
                        case when s.status = 'running' then 'infinity' else s.started_at end)) \
                    * me.span as span \
             from step_runs s, me where s.id <> me.id \
         ) \
         select count(*), coalesce(( \
             select sum(extract(epoch from upper(u) - lower(u))) \
             from unnest((select range_agg(span) from others)) as u \
         ), 0)::float8 \
         from others where not isempty(span)",
    )
    .bind(run_id)
    .fetch_one(pool)
    .await
}

impl<R: ContainerRuntime, T: TokenSource> AgentRunner<R, T> {
    /// Run one step with this runtime (the trait impl below fixes Docker).
    pub async fn execute(&self, req: &p::StepRequest) -> Result<p::StepResult> {
        self.execute_with(req, None, None).await
    }

    /// `execute` with the model and effort the config chose for the step (`None`: the adapter's defaults).
    pub async fn execute_with(
        &self,
        req: &p::StepRequest,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<p::StepResult> {
        self.execute_past(req, model, effort, None).await
    }

    /// `waiting_first`: see [`run_step_past`].
    async fn execute_past(
        &self,
        req: &p::StepRequest,
        model: Option<&str>,
        effort: Option<&str>,
        waiting_first: Option<i64>,
    ) -> Result<p::StepResult> {
        // Shape, Design, Cut, Rebase, Check, Test, Build, Resolve and Accept are a feature's steps: `bug_id` of the request is the
        // feature id.
        let mut spec = if matches!(
            req.step,
            p::Step::Shape
                | p::Step::Design
                | p::Step::Cut
                | p::Step::Rebase
                | p::Step::Check
                | p::Step::Test
                | p::Step::Build
                | p::Step::Resolve
                | p::Step::Accept
        ) {
            StepSpec::for_feature(spec_step(req.step), req.bug_id, req.prompt.clone())
        } else {
            StepSpec::new(spec_step(req.step), req.bug_id, req.prompt.clone())
        };
        if let Some(m) = model {
            spec.model = m.to_owned();
        }
        if let Some(e) = effort {
            spec.effort = e.to_owned();
        }
        spec.budget_tokens = self.budget_tokens;
        spec.story_id = req.story_id.clone();
        if req.step == p::Step::Check {
            spec.budget_tokens = spec
                .budget_tokens
                .min(b42_runner::spec::CHECK_BUDGET_TOKENS);
        }
        spec.wall_timeout = self.timeout;
        spec.pack = req.context_pack.iter().cloned().collect();
        let repo_url = format!("{}/{}.git", self.git_base, req.repo.github);
        let policy = default_policy(&repo_url, &req.repo.default_branch)?;
        spec.allow = policy.allow;
        // SYS-69: the repository's own rules, for every step.
        if let Some(notes) = &policy.notes {
            spec.prompt.push_str(&format!(
                "\n\nRules of this repository (its bureau42.toml on the default branch):\n{notes}\n"
            ));
        }
        let run = RunRequest {
            spec,
            repo_url,
            base_branch: req.base_branch.clone(),
            merge_branch: req.merge_branch.clone(),
            image: policy.image.unwrap_or_else(|| self.image.clone()),
            runs_dir: self.runs_dir.clone(),
        };
        let failed = |reason, detail: String| p::StepResult {
            status: p::StepStatus::Failed { reason, detail },
            repo_dir: PathBuf::new(),
            base_sha: String::new(),
            commits: vec![],
            merge_head: None,
        };
        let o = match run_step_past(
            &self.pool,
            &self.runtime,
            &self.tokens,
            self.agent.as_ref(),
            &run,
            waiting_first,
        )
        .await
        {
            Ok(o) => o,
            Err(e) => {
                return match e.downcast_ref::<RunnerError>() {
                    Some(RunnerError::SameInput { .. }) => {
                        Ok(failed(p::FailReason::SameInput, e.to_string()))
                    }
                    // SYS-38: nothing started; the lanes leave the work as it is (see
                    // `b42_bug::ports::PlanWindowHeld`) and the next pass asks again.
                    // SYS-64: a deploy's hold waits the same way.
                    // #159: so does a hit usage limit.
                    // F188: and a bug put first.
                    // SYS-120: and a budget with no room.
                    // SYS-171: and the owner's pause.
                    Some(
                        RunnerError::UsageGuard { .. }
                        | RunnerError::Budget(_)
                        | RunnerError::Held { .. }
                        | RunnerError::Paused(_)
                        | RunnerError::BugFirst { .. }
                        | RunnerError::UsageLimit(_),
                    ) => Err(anyhow::Error::new(b42_bug::ports::PlanWindowHeld(
                        e.to_string(),
                    ))),
                    None => Err(e),
                };
            }
        };
        // #159: the run that hit the usage limit is no failure either. The work item stays as
        // it is and nothing of the run is taken over.
        if o.exit_reason.as_deref() == Some("usage-limit") {
            let why = if self.agent.run_window().is_some() {
                format!("waiting: {} plan usage limit was hit", self.agent.id().0)
            } else {
                match b42_store::usage::limit_hold(&self.pool).await? {
                    Some(hold) => RunnerError::UsageLimit(hold).to_string(),
                    None => "waiting: Claude's usage limit was hit".to_owned(),
                }
            };
            return Err(anyhow::Error::new(b42_bug::ports::PlanWindowHeld(format!(
                "{why} (run {})",
                o.run_id
            ))));
        }
        // #403: nor is one that broke off on a tokens-per-minute limit: the next pass runs it.
        if o.exit_reason.as_deref() == Some("rate-limit") {
            return Err(anyhow::Error::new(b42_bug::ports::PlanWindowHeld(format!(
                "waiting: {} hit its tokens-per-minute limit (run {})",
                self.agent.id().0,
                o.run_id
            ))));
        }
        let status = if o.status == "succeeded" {
            p::StepStatus::Succeeded
        } else {
            let stderr = o.agent_stderr.trim();
            let (reason, detail) = match o.exit_reason.as_deref() {
                Some("budget") => (
                    p::FailReason::Budget,
                    format!(
                        "token budget of {} used up ({} tokens)",
                        self.budget_tokens,
                        o.usage.total_tokens()
                    ),
                ),
                Some("timeout") => {
                    // #459: what is needed to tell why, before anyone changes the limit.
                    let committed = if o.commits.is_empty() {
                        "it had not committed"
                    } else {
                        "it had committed"
                    };
                    // A failed read must not lose the timeout itself.
                    let beside = match beside(&self.pool, o.run_id).await {
                        Ok((0, _)) => "no other run ran beside it".to_owned(),
                        Ok((runs, secs)) => format!(
                            "other runs beside it: {runs}, for {secs:.0} s of its time in total"
                        ),
                        Err(e) => format!("the runs beside it could not be read: {e}"),
                    };
                    (
                        p::FailReason::Timeout,
                        format!(
                            "the step ran longer than {} s; {committed}; {beside}",
                            self.timeout.as_secs()
                        ),
                    )
                }
                _ => (
                    p::FailReason::AgentError,
                    match &o.agent_error {
                        Some(message) => message.clone(),
                        None if stderr.is_empty() => "the agent exited with an error".to_owned(),
                        None => stderr.to_owned(),
                    },
                ),
            };
            p::StepStatus::Failed { reason, detail }
        };
        Ok(p::StepResult {
            status,
            commits: commit_infos(&o.work_dir, &o.commits)?,
            repo_dir: o.work_dir,
            base_sha: o.base_sha,
            merge_head: o.merge_head,
        })
    }
}

impl<R: ContainerRuntime, T: TokenSource> AgentRunner<R, T> {
    /// [`AgentRunner::execute_with`], told by `gate` whether the step of a bug put first could
    /// start: while it could not, that bug holds no other run (#190, F188).
    pub async fn execute_gated(
        &self,
        req: &p::StepRequest,
        model: Option<&str>,
        effort: Option<&str>,
        gate: &dyn b42_feature::ports::StepGate,
    ) -> Result<p::StepResult> {
        let waiting = b42_feature::sched::waiting_bug_first(&self.pool, gate).await?;
        self.execute_past(req, model, effort, waiting).await
    }
}

#[async_trait]
impl p::StepRunner for AgentRunner<DockerCli, Keychain> {
    async fn run(&self, req: &p::StepRequest) -> Result<p::StepResult> {
        self.execute(req).await
    }
}
