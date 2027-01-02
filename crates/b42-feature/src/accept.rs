//! The Accept lane of G4 (B2): the Accept step of one `built` feature, its paths check, the
//! `accept/<n>` pull request through the merge queue, and `built` to `accepted` (SYS-47, SYS-48;
//! ADR-0017).
//!
//! It is the story lane's loop for a row of `accepts`: the step writes tests only, from the
//! feature's `## Acceptance demo` and the public interface, without the story tests in its
//! context pack (G4 Q1 A). The daemon checks that only the feature's acceptance tests changed, that no
//! `never:` path did, that CI on the pushed branch is green and that its JUnit report shows
//! acceptance tests that ran and passed; the pull request then goes into
//! the bug lane's merge queue on that proof (ADR-0013 for stories, ADR-0002 for bugs), and when
//! it is merged and `main` is green the feature becomes `accepted`.
//!
//! ```text
//! built ─► ready ──Accept──► testing ──CI green──► green ──queue──► queued ──merged, main green──► accepted
//!            ▲ ▲                │ red scenario: a `bug` issue per failing test
//!            │ └── all fixed ── fixing
//!            └── retry ─── exception ◄── broken twice, red again, a dropped bug, queue, main
//! ```
//!
//! The feature stays `built` while the lane runs: `built` goes to `accepted` or `dropped`, never
//! to `exception` (SYS-51), so the lane's own state, retries and Inbox item are in `accepts`.
//!
//! A skipped test did not run. No report, or one that cannot be read, is a rejected result
//! (owner decision 2026-12-25). Which scenario a test covers is not checked: nothing records it in
//! a form the daemon can read.
//!
//! An accepted feature's issue gets one comment naming the pull request and the merge commit and
//! is closed as completed (#319). The feature is `accepted` first: a close that fails is tried
//! again on a later pass, and an issue that is closed already is left as it is.
//!
//! A question of an accepted Accept handoff holds the next Accept run and the queueing of the
//! pull request until its answer is written (SYS-141 to SYS-143); CI waits, bugs and queue polls
//! go on.
//!
//! A red `main` at the merge commit on an acceptance test is the monitor's (SYS-54): it opens the
//! `bug` issue, and the lane waits in `queued` until the head of `main` is green. Any other red
//! `main` there is an Inbox exception.
//!
//! An acceptance test that is red on its own scenario is a finding, not a rejected result
//! (SYS-49): the lane opens one `bug` issue per failing test, waits in `fixing` until the bug lane
//! has fixed them all, then runs Accept again. The bug lane proves each bug with a test of its
//! own on the default branch; the acceptance test stays on the unmerged `accept/<n>`. A second
//! red round is an Inbox exception, and so is a bug the owner dropped.

use crate::ports::{UndoHost, read_answer, sent_back};
use crate::sched::AcceptStepper;
use crate::shape::{DROP, Outcome, RETRY};
use crate::state::State;
use crate::store as feature_store;
use crate::story::{
    Carrier, Undone, asked_retry, failure_text, revert_merged, undone, undone_stories,
};
use anyhow::{Context, Result};
use b42_auto::classify::Thing;
use b42_auto::undo::{self, MergedPull, Work as UndoWork, carry};
use b42_bug::ci_outage;
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::policy::Policy;
use b42_bug::ports::{
    CiStatus, CommitInfo, FailReason, FailedTest, IssueForge, QueueState, RepoRef, Step,
    StepRequest, StepStatus, TestCase, TestOutcome,
};
use b42_bug::prompts::tail;
use b42_bug::question;
use b42_bug::testid::{self, Acceptance};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const ACCEPT: &str = include_str!("../../../playbooks/accept.md");

/// The states of `accepts.state` (see the module doc).
pub mod state {
    pub const READY: &str = "ready";
    pub const TESTING: &str = "testing";
    pub const FIXING: &str = "fixing";
    pub const GREEN: &str = "green";
    pub const QUEUED: &str = "queued";
    pub const ACCEPTED: &str = "accepted";
    pub const EXCEPTION: &str = "exception";
    pub const DROPPED: &str = "dropped";
}

/// The branch of feature issue `n`'s acceptance tests.
pub fn branch(n: i32) -> String {
    format!("accept/{n}")
}

/// Where the Accept step writes its handoff (SYS-32).
pub fn handoff_path(n: i32) -> String {
    format!(
        "{}/{}.md",
        handoff::dir(Work::Feature, n),
        Step::Accept.as_str()
    )
}

/// The hidden line of a bug issue opened for the red acceptance test `test` (`<path>::<name>`) of
/// feature issue `n`: while such an issue is open, no second one is opened.
pub fn bug_marker(n: i32, test: &str) -> String {
    format!("<!-- b42:acceptance feature={n} test={test} -->")
}

/// The `## Acceptance demo` section of a feature's `feature.md`: from its heading to the next
/// heading of the same or a higher level. `None` when there is none or it is empty.
pub fn acceptance_demo(feature_md: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in feature_md.lines() {
        let t = line.trim_end();
        if inside {
            if t.starts_with("# ") || t.starts_with("## ") {
                break;
            }
            out.push(t);
        } else if t.eq_ignore_ascii_case("## acceptance demo") {
            inside = true;
            out.push(t);
        }
    }
    let text = out.join("\n");
    text.lines()
        .skip(1)
        .any(|l| !l.trim().is_empty())
        .then(|| text.trim_end().to_owned())
}

/// What the `acceptance` path of a feature is.
fn kind(path: &str) -> &'static str {
    if path.ends_with('/') {
        "folder"
    } else {
        "file"
    }
}

/// SYS-47: every file the commits touch is an acceptance test of `n` (the `acceptance` key of
/// `bureau42.toml`, default `tests/acceptance/<n>/`) and on no `never:` path,
/// and there is at least one. `Err` is the reason fed back as new input. The handoff is not in
/// `commits` (strip it first).
pub fn check_accept_paths(policy: &Policy, n: i32, commits: &[CommitInfo]) -> Result<(), String> {
    let mut files: Vec<&str> = commits
        .iter()
        .flat_map(|c| c.files.iter().map(String::as_str))
        .collect();
    files.sort_unstable();
    files.dedup();
    let acceptance = policy.acceptance(n);
    let dir = &acceptance.path;
    let kind = kind(dir);
    if files.is_empty() {
        return Err(format!(
            "The Accept step left no acceptance test. Commit the tests, in {dir}, and the handoff."
        ));
    }
    let never: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| policy.is_never_path(f))
        .collect();
    let outside: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| !acceptance.owns_path(f) && !never.contains(f))
        .collect();
    let mut reasons = Vec::new();
    if !never.is_empty() {
        reasons.push(format!(
            "The commit touches paths that are never to change: {}.",
            never.join(", ")
        ));
    }
    if !outside.is_empty() {
        reasons.push(format!(
            "The commit touches files outside the acceptance {kind} ({dir}): {}. The Accept step \
             writes acceptance tests there and nothing else.",
            outside.join(", ")
        ));
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(reasons.join(" "))
    }
}

/// SYS-47: a green run proves nothing unless its report shows that acceptance tests of `n` ran
/// and passed: at least one, and one in every test file of `files`. `Err` is the reason fed
/// back as new input.
pub fn check_accept_evidence(
    acceptance: &Acceptance,
    files: &[String],
    cases: &[TestCase],
) -> Result<(), String> {
    let mut passed: Vec<&str> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for c in cases.iter().filter(|c| acceptance.owns(&c.classname)) {
        match c.outcome {
            TestOutcome::Passed => passed.push(&c.classname),
            TestOutcome::Failed => failed.push(testid::test_id(&c.classname, &c.name)),
            TestOutcome::Skipped => {}
        }
    }
    if !failed.is_empty() {
        return Err(format!(
            "CI is green, but its report names failing acceptance tests: {}.",
            failed.join(", ")
        ));
    }
    if passed.is_empty() {
        return Err(format!(
            "CI is green, but its report shows no test in {} that ran and passed (a skipped \
             test did not run).",
            acceptance.path
        ));
    }
    let empty: Vec<&str> = files
        .iter()
        .filter(|f| testid::is_test_file(f))
        .filter(|f| !passed.iter().any(|c| testid::holds(f, c)))
        .map(String::as_str)
        .collect();
    if !empty.is_empty() {
        return Err(format!(
            "CI is green, but its report shows no test that ran and passed in: {}.",
            empty.join(", ")
        ));
    }
    Ok(())
}

/// `#4, #5`.
fn numbers(issues: &[i32]) -> String {
    let v: Vec<String> = issues.iter().map(|i| format!("#{i}")).collect();
    v.join(", ")
}

/// Prompt and pack of the Accept step (`playbooks/accept.md`). The pack holds the acceptance demo
/// and the test command; it does not hold the story tests or the story diffs (SYS-47).
pub fn accept_prompt(
    n: i32,
    title: &str,
    demo: &str,
    policy: &Policy,
    input: Option<&str>,
) -> (String, Vec<(String, String)>) {
    let accept_dir = policy.acceptance(n).path;
    let hpath = handoff_path(n);
    let nn = n.to_string();
    let prev = input.map(tail);
    let mut vars = vec![
        ("demo", demo),
        ("test", policy.test_command.as_str()),
        ("accept_dir", accept_dir.as_str()),
        ("accept_kind", kind(&accept_dir)),
        ("n", nn.as_str()),
        ("title", title),
        ("handoff", hpath.as_str()),
    ];
    let mut pack = vec![
        ("00-acceptance-demo.md".to_string(), demo.to_owned()),
        (
            "10-test-command.txt".to_string(),
            policy.test_command.clone(),
        ),
    ];
    if let Some(t) = &prev {
        vars.push(("previous_attempt", t.as_str()));
        pack.push(("20-previous-attempt.txt".into(), t.clone()));
    }
    let mut p = playbook::render(
        playbook::section(ACCEPT, "prompt").expect("accept playbook"),
        &vars,
    )
    .expect("accept playbook renders");
    if prev.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(ACCEPT, "retry").expect("accept playbook"),
                &vars,
            )
            .expect("accept playbook renders"),
        );
    }
    (p, pack)
}

/// One row of `accepts`.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AcceptRow {
    pub feature_id: i64,
    pub state: String,
    pub branch: Option<String>,
    pub pr_number: Option<i32>,
    pub head_sha: Option<String>,
    pub ci_url: Option<String>,
    pub test_files: Vec<String>,
    pub inbox_item_id: Option<i64>,
    pub retries: i32,
    pub input: Option<String>,
    pub resume_state: Option<String>,
    pub detail: String,
    pub queue_entry_id: Option<i64>,
    pub merge_sha: Option<String>,
    pub queue_retries: i32,
    pub red_rounds: i32,
    pub bug_issues: Vec<i32>,
    /// The feature's issue is closed, or was found closed (#319).
    pub issue_closed: bool,
}

const SELECT: &str = "select feature_id, state, branch, pr_number, head_sha, ci_url, test_files, \
    inbox_item_id, retries, input, resume_state, detail, queue_entry_id, merge_sha, queue_retries, \
    red_rounds, bug_issues, issue_closed from accepts";

pub async fn get(pool: &PgPool, feature_id: i64) -> Result<Option<AcceptRow>> {
    Ok(
        sqlx::query_as::<_, AcceptRow>(&format!("{SELECT} where feature_id = $1"))
            .bind(feature_id)
            .fetch_optional(pool)
            .await?,
    )
}

async fn save(db: impl sqlx::PgExecutor<'_>, a: &AcceptRow) -> Result<()> {
    sqlx::query(
        "update accepts set state=$2, branch=$3, pr_number=$4, head_sha=$5, ci_url=$6, \
         test_files=$7, inbox_item_id=$8, retries=$9, input=$10, resume_state=$11, detail=$12, \
         queue_entry_id=$13, merge_sha=$14, queue_retries=$15, red_rounds=$16, bug_issues=$17, \
         accepted_at = case when $2 = 'accepted' then coalesce(accepted_at, now()) else accepted_at end \
         where feature_id=$1",
    )
    .bind(a.feature_id)
    .bind(&a.state)
    .bind(&a.branch)
    .bind(a.pr_number)
    .bind(&a.head_sha)
    .bind(&a.ci_url)
    .bind(&a.test_files)
    .bind(a.inbox_item_id)
    .bind(a.retries)
    .bind(&a.input)
    .bind(&a.resume_state)
    .bind(&a.detail)
    .bind(a.queue_entry_id)
    .bind(&a.merge_sha)
    .bind(a.queue_retries)
    .bind(a.red_rounds)
    .bind(&a.bug_issues)
    .execute(db)
    .await
    .context("cannot save accept")?;
    Ok(())
}

async fn set_handoff(db: impl sqlx::PgExecutor<'_>, feature_id: i64, text: &str) -> Result<()> {
    sqlx::query("update accepts set handoff = $2 where feature_id = $1")
        .bind(feature_id)
        .bind(text)
        .execute(db)
        .await
        .context("cannot save the handoff")?;
    Ok(())
}

/// The ports of the Accept lane are the story lane's.
pub type Ports = crate::story::Ports;

pub struct AcceptLane {
    pool: PgPool,
    ports: Ports,
    /// Opens the `bug` issues of red acceptance tests and closes accepted features' issues.
    forge: Arc<dyn IssueForge>,
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    /// When each (feature, commit) was first seen waiting for CI. Lost on a restart, which only
    /// restarts the wait.
    ci_waits: Mutex<HashMap<(i64, String), Instant>>,
    /// Without it an open undo only holds the lane.
    undo: Option<Arc<dyn UndoHost>>,
}

impl AcceptLane {
    /// The lane with what it needs to carry out an undo (ADR-0034).
    pub fn with_undo(self, undo: Arc<dyn UndoHost>) -> AcceptLane {
        AcceptLane {
            undo: Some(undo),
            ..self
        }
    }
}

// An open undo of an Accept `retry` (ADR-0034).
impl AcceptLane {
    /// One tick of the undo of `decision`, as the story lane's.
    async fn carry_undo(&self, f: &feature_store::Feature, decision: i64) -> Result<Outcome> {
        let Some(host) = self.undo.as_deref() else {
            return Ok(Outcome::Waiting);
        };
        let repo = self.repo(f.repo_id).await?;
        let d = undone(&self.pool, decision).await?;
        let carrier = Carrier { host, repo: &repo };
        let mut work = UndoWork::default();
        let rewind = if d.reverting {
            revert_merged(&self.pool, repo.id, decision).await?
        } else {
            work = self.stop_for_undo(f.id, decision).await?;
            work.merged.is_empty()
        };
        if rewind
            && f.state()? != State::Dropped
            && let Some(mut a) = get(&self.pool, f.id).await?
        {
            self.rewind(&mut a, f, &repo, host, &d).await?;
        }
        carry(&self.pool, repo.id, decision, &work, &carrier, &carrier).await?;
        Ok(if rewind {
            Outcome::Advanced
        } else {
            Outcome::Waiting
        })
    }

    async fn stop_for_undo(&self, feature_id: i64, decision: i64) -> Result<UndoWork> {
        let Some(a) = get(&self.pool, feature_id).await? else {
            return Ok(UndoWork::default());
        };
        let cancelled: Option<(Option<i64>,)> = sqlx::query_as(
            "update queue_entries set state = 'cancelled', detail = $2, updated_at = now() \
             where id = $1 and state in ('queued', 'updating', 'checking') returning ask_item_id",
        )
        .bind(a.queue_entry_id)
        .bind(format!("stopped by undo of decision {decision}"))
        .fetch_optional(&self.pool)
        .await?;
        if cancelled.is_some() {
            sqlx::query("update accepts set queue_entry_id = null where feature_id = $1")
                .bind(feature_id)
                .execute(&self.pool)
                .await?;
        }
        // Read after the stop: it cannot be merged any more.
        let merged: Option<String> = sqlx::query_scalar(
            "select coalesce(a.merge_sha, e.merged_sha) from accepts a \
             left join queue_entries e on e.id = a.queue_entry_id and e.state = 'merged' \
             where a.feature_id = $1",
        )
        .bind(feature_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(UndoWork {
            items: [a.inbox_item_id, cancelled.and_then(|c| c.0)]
                .into_iter()
                .flatten()
                .collect(),
            merged: a
                .pr_number
                .zip(merged)
                .map(|(number, sha)| MergedPull { number, sha })
                .into_iter()
                .collect(),
            ..UndoWork::default()
        })
    }

    /// Put the branch back, ask about the exception again and make an `accepted` feature
    /// `built`. This is no move of [`crate::state::allowed`].
    async fn rewind(
        &self,
        a: &mut AcceptRow,
        f: &feature_store::Feature,
        repo: &RepoRef,
        host: &dyn UndoHost,
        d: &Undone,
    ) -> Result<()> {
        anyhow::ensure!(
            d.item_case == RETRY,
            "the Accept lane cannot undo a `{}` decision",
            d.item_case
        );
        let n = f.issue_number;
        let asked = asked_retry(&d.asked)?;
        let mut resume = asked.resume.to_owned();
        let mut note = format!("bureau42's decision {} was undone.", d.number);
        if d.reverting {
            // The merged pull request cannot be used again: Accept writes its tests anew.
            resume = state::READY.into();
            a.branch = None;
            a.pr_number = None;
            a.head_sha = None;
            a.ci_url = None;
            a.merge_sha = None;
            a.test_files.clear();
        } else {
            match (&d.head, &a.branch) {
                (Some(head), Some(br)) => host.restore_branch(repo, br, head).await?,
                (Some(_), None) => {}
                (None, _) => {
                    note.push_str(" No head was recorded, so the branch stays as it is.");
                }
            }
        }
        a.queue_entry_id = None;
        a.retries = 0;
        a.queue_retries = 0;
        a.red_rounds = 0;
        a.bug_issues.clear();
        a.input = None;
        a.detail = asked.text.to_owned();
        let id = self
            .ports
            .inbox
            .raise(
                "exception",
                &format!("feature #{n} acceptance"),
                asked.title,
                &format!("{note}\n\n{}", asked.body),
                &[RETRY, DROP],
            )
            .await?;
        a.inbox_item_id = Some(id);
        a.resume_state = Some(resume);
        a.state = state::EXCEPTION.into();
        save(&self.pool, a).await?;
        if d.reverting {
            // The issue is to be closed again when the feature is accepted again.
            sqlx::query(
                "update accepts set accepted_at = null, issue_closed = false \
                 where feature_id = $1",
            )
            .bind(f.id)
            .execute(&self.pool)
            .await?;
        }
        sqlx::query("update features set state = $2 where id = $1 and state = $3")
            .bind(f.id)
            .bind(State::Built.as_str())
            .bind(State::Accepted.as_str())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl AcceptStepper for AcceptLane {
    async fn tick(&self, feature_id: i64) -> Result<Outcome> {
        AcceptLane::tick(self, feature_id).await
    }
}

impl AcceptLane {
    pub fn new(pool: PgPool, ports: Ports, forge: Arc<dyn IssueForge>) -> AcceptLane {
        AcceptLane {
            pool,
            ports,
            forge,
            undo: None,
            now: Arc::new(Instant::now),
            ci_waits: Mutex::new(HashMap::new()),
        }
    }

    /// Replace the time source (tests).
    pub fn with_clock(mut self, now: Arc<dyn Fn() -> Instant + Send + Sync>) -> AcceptLane {
        self.now = now;
        self
    }

    /// Do the next unit of work for `feature_id`, a `built` feature. `Advanced`: tick again.
    /// `Waiting`: CI, the queue or the owner's answer is not in yet. `Stopped`: nothing more
    /// happens (`accepted`, `dropped`, or a feature that is not `built`). An error after the
    /// feature became `accepted` means its issue is still to be closed.
    pub async fn tick(&self, feature_id: i64) -> Result<Outcome> {
        let out = b42_store::unsaved::until_saved(self.tick_marked(feature_id)).await?;
        if out == Outcome::Stopped {
            self.close_issue(feature_id).await?;
        }
        Ok(out)
    }

    /// #319: close the issue of an `accepted` feature with one comment, unless that is done.
    async fn close_issue(&self, feature_id: i64) -> Result<()> {
        let Some(a) = get(&self.pool, feature_id).await? else {
            return Ok(());
        };
        let Some(pr) = a.pr_number.filter(|_| !a.issue_closed) else {
            return Ok(());
        };
        let f = feature_store::get(&self.pool, feature_id)
            .await?
            .with_context(|| format!("no feature {feature_id}"))?;
        if f.state()? != State::Accepted {
            return Ok(());
        }
        let repo = self.repo(f.repo_id).await?;
        let n = f.issue_number;
        // Closed by hand, or by an attempt whose answer was lost: no second comment.
        if self.forge.closed_as(&repo, n).await?.is_none() {
            // The row has no merge commit if the daemon stopped between the two saves.
            let sha = match a.merge_sha {
                Some(sha) => sha,
                None => self
                    .ports
                    .code
                    .pr_merge_sha(&repo, pr)
                    .await?
                    .with_context(|| format!("pull request {pr} has no merge commit"))?,
            };
            let comment = format!("Accepted in #{pr} ({sha}).");
            self.forge.close_once(&repo, n, &comment).await?;
        }
        sqlx::query("update accepts set issue_closed = true where feature_id = $1")
            .bind(feature_id)
            .execute(&self.pool)
            .await
            .context("cannot save that the issue is closed")?;
        Ok(())
    }

    async fn tick_marked(&self, feature_id: i64) -> Result<Outcome> {
        let mut f = feature_store::get(&self.pool, feature_id)
            .await?
            .with_context(|| format!("no feature {feature_id}"))?;
        // Before the state: an undo reaches an `accepted` feature too.
        if let Some(decision) = undo::open(&self.pool, &Thing::Acceptance(feature_id)).await? {
            return self.carry_undo(&f, decision).await;
        }
        // No Accept step and no merge while a story of the feature is being undone.
        if !undone_stories(&self.pool, feature_id).await?.is_empty() {
            return Ok(Outcome::Waiting);
        }
        if f.state()? != State::Built {
            return Ok(Outcome::Stopped);
        }
        sqlx::query("insert into accepts (feature_id) values ($1) on conflict do nothing")
            .bind(feature_id)
            .execute(&self.pool)
            .await?;
        let mut a = get(&self.pool, feature_id)
            .await?
            .context("accept row vanished")?;
        let repo = self.repo(f.repo_id).await?;
        let n = f.issue_number;
        let out = match a.state.as_str() {
            state::READY => self.accept(&mut a, &repo, &f).await?,
            state::TESTING => self.check_ci(&mut a, &repo, &f).await?,
            state::FIXING => self.fixing(&mut a, &repo, n).await?,
            state::GREEN => self.enqueue(&mut a, &repo, &f).await?,
            state::QUEUED => self.queued(&mut a, &repo, &mut f).await?,
            state::EXCEPTION => self.exception(&mut a, &repo, n).await?,
            state::ACCEPTED | state::DROPPED => Outcome::Stopped,
            other => anyhow::bail!("unknown accept state {other:?}"),
        };
        save(&self.pool, &a).await?;
        Ok(out)
    }

    async fn repo(&self, id: i64) -> Result<RepoRef> {
        let (id, name, github, default_branch): (i64, String, String, String) =
            sqlx::query_as("select id, name, github, default_branch from repos where id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .context("unknown repo")?;
        Ok(RepoRef {
            id,
            name,
            github,
            default_branch,
        })
    }

    async fn policy(&self, repo: &RepoRef) -> Result<Policy> {
        let toml = self
            .ports
            .code
            .read_file(repo, &repo.default_branch, "bureau42.toml")
            .await?;
        Policy::from_toml(toml.as_deref())
    }

    /// Stop the lane and raise an Inbox exception. `resume` is where `retry` goes back to; `text`
    /// becomes that run's new input.
    async fn raise(
        &self,
        a: &mut AcceptRow,
        n: i32,
        resume: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        let rerun = if a.retries > 0 {
            " after one automatic rerun"
        } else {
            ""
        };
        let again = match (resume, &a.merge_sha) {
            (state::QUEUED, Some(_)) => "read CI on the default branch at the merge commit again",
            (state::QUEUED, None) => "queue the pull request again",
            _ => "run the step again with the error text above (and your note) as new input",
        };
        let body = format!(
            "The acceptance of F{n} stopped.\n\n\
             What happened: {title}.\n\n\
             What was tried: the work of the `{resume}` state ran{rerun}. The error text:\n\n{text}\n\n\
             What each option does:\n\
             - {RETRY}: {again}\n\
             - {DROP}: leave the feature `built`, nothing more runs for its acceptance\n"
        );
        let id = self
            .ports
            .inbox
            .raise(
                "exception",
                &format!("feature #{n} acceptance"),
                &format!("F{n} acceptance: {title}"),
                &body,
                &[RETRY, DROP],
            )
            .await?;
        a.inbox_item_id = Some(id);
        a.resume_state = Some(resume.into());
        a.detail = text;
        a.state = state::EXCEPTION.into();
        Ok(Outcome::Advanced)
    }

    /// One automatic rerun with `text` as new input, then an exception (SYS-9, SYS-47).
    async fn retry_or_raise(
        &self,
        a: &mut AcceptRow,
        n: i32,
        resume: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        if a.retries < 1 {
            a.retries += 1;
            a.input = Some(text);
            a.state = resume.into();
            Ok(Outcome::Advanced)
        } else {
            self.raise(a, n, resume, title, text).await
        }
    }

    async fn step_failed(
        &self,
        a: &mut AcceptRow,
        n: i32,
        reason: FailReason,
        detail: String,
    ) -> Result<Outcome> {
        let title = match reason {
            FailReason::Budget => "accept step over budget",
            FailReason::Timeout => "accept step timed out",
            FailReason::SameInput => "accept step refused: same input",
            FailReason::AgentError => "accept step failed",
        };
        match reason {
            FailReason::AgentError => self.retry_or_raise(a, n, state::READY, title, detail).await,
            _ => self.raise(a, n, state::READY, title, detail).await,
        }
    }

    async fn ci_wait_expired(&self, a: &AcceptRow, repo: &RepoRef, sha: &str) -> Result<bool> {
        let timeout = self.policy(repo).await?.ci_timeout;
        let now = (self.now)();
        let key = (a.feature_id, sha.to_owned());
        let first = {
            let mut waits = self.ci_waits.lock().unwrap();
            waits.retain(|(f, c), _| *f != a.feature_id || c == sha);
            *waits.entry(key.clone()).or_insert(now)
        };
        if now.saturating_duration_since(first) < timeout {
            return Ok(false);
        }
        self.ci_waits.lock().unwrap().remove(&key);
        Ok(true)
    }

    /// CI of `sha` did not start (#182): the step is not judged. Ask for CI again when due,
    /// tell the owner once, and wait; the CI timeout starts over when CI runs.
    async fn ci_not_started(
        &self,
        a: &AcceptRow,
        repo: &RepoRef,
        sha: &str,
        url: &str,
        reason: &str,
    ) -> Result<Outcome> {
        self.ci_waits
            .lock()
            .unwrap()
            .remove(&(a.feature_id, sha.to_owned()));
        if ci_outage::waits(&self.pool, repo.id, sha).await?
            && let Err(e) = self.ports.code.restart_ci(repo, sha).await
        {
            eprintln!("b42: cannot run CI of {sha} again: {e:#}");
        }
        if ci_outage::claim_tell(&self.pool, repo.id).await? {
            let (subject, title, body) = ci_outage::item(&repo.github, reason, url);
            let raised = self
                .ports
                .inbox
                .raise("exception", &subject, &title, &body, ci_outage::OPTIONS)
                .await;
            if let Err(e) = raised {
                ci_outage::untell(&self.pool, repo.id).await?;
                return Err(e);
            }
        }
        Ok(Outcome::Waiting)
    }

    // ready: run Accept, check the commit (SYS-47), push `accept/<n>`.
    async fn accept(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<Outcome> {
        let n = f.issue_number;
        if self.held(a, repo, f).await? {
            return Ok(Outcome::Waiting);
        }
        let policy = self.policy(repo).await?;
        let hpath = handoff_path(n);
        let feature_md = self
            .ports
            .code
            .read_file(
                repo,
                &repo.default_branch,
                &format!("docs/features/{n}/feature.md"),
            )
            .await?;
        let Some(demo) = feature_md.as_deref().and_then(acceptance_demo) else {
            let text = format!(
                "docs/features/{n}/feature.md on {} has no `## Acceptance demo` section with \
                 scenarios; the Accept step has nothing to write tests from.",
                repo.default_branch
            );
            return self
                .raise(a, n, state::READY, "no acceptance demo", text)
                .await;
        };
        let (prompt, mut pack) = accept_prompt(n, &f.title, &demo, &policy, a.input.as_deref());
        let work = question::Work::Acceptance(f.id);
        if let Some(answers) = question::answers(&self.pool, &work).await? {
            pack.push(("30-owner-answers.md".into(), answers));
        }
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Accept,
                bug_id: f.id,
                story_id: None,
                prompt,
                context_pack: pack,
                base_branch: repo.default_branch.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self.step_failed(a, n, reason, detail).await;
        }
        let commits = handoff::strip(&res.commits, &hpath);
        if let Err(m) = check_accept_paths(&policy, n, &commits) {
            return self
                .retry_or_raise(a, n, state::READY, "Accept rejected", m)
                .await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(a, n, state::READY, "Accept rejected", m)
                    .await;
            }
        };
        let br = branch(n);
        // The branch may hold an earlier attempt: replace it.
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &br, true)
            .await?;
        let mut files: Vec<String> = commits.iter().flat_map(|c| c.files.clone()).collect();
        files.sort();
        files.dedup();
        a.test_files = files;
        a.branch = Some(br);
        a.head_sha = Some(sha);
        a.input = None;
        a.state = state::TESTING.into();
        // One transaction: a question is recorded exactly when its run is.
        let mut transaction = self.pool.begin().await?;
        set_handoff(&mut *transaction, f.id, &brief).await?;
        let items = question::record(
            &mut transaction,
            &work,
            Step::Accept,
            a.branch.as_deref(),
            &hpath,
            &brief,
        )
        .await?;
        save(&mut *transaction, a).await?;
        transaction.commit().await?;
        for item in items {
            if let Err(e) = self.ports.inbox.toast(item).await {
                eprintln!("b42: toast of inbox item {item}: {e:#}");
            }
        }
        Ok(Outcome::Advanced)
    }

    /// The answer gate of the acceptance: write what is answered, rebuild the description of an
    /// open pull request if that changed it, and say whether a question still holds the lane.
    async fn held(
        &self,
        a: &AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<bool> {
        let work = question::Work::Acceptance(f.id);
        let gate = question::gate(&self.pool, &*self.ports.code, repo, &work).await?;
        if gate.wrote
            && let Some(pr) = a.pr_number
        {
            // The answers are written either way: a stale description does not stop the lane.
            let rebuilt = async {
                let body = self.pr_description(a, repo, f).await?;
                self.ports.code.edit_pr_body(repo, pr, &body).await
            };
            if let Err(e) = rebuilt.await {
                eprintln!("b42: description of pull request {pr}: {e:#}");
            }
        }
        Ok(gate.held)
    }

    // testing: wait for CI on the pushed branch; green opens the pull request.
    async fn check_ci(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<Outcome> {
        let n = f.issue_number;
        let sha = a.head_sha.clone().context("testing without head_sha")?;
        let status = self.ports.code.ci_status(repo, &sha).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &sha).await?;
        }
        match status {
            CiStatus::NotStarted { url, reason } => {
                self.ci_not_started(a, repo, &sha, &url, &reason).await
            }
            CiStatus::Pending => {
                if !self.ci_wait_expired(a, repo, &sha).await? {
                    return Ok(Outcome::Waiting);
                }
                let text = format!("timed out waiting for CI on the Accept commit {sha}");
                self.raise(a, n, state::READY, "CI did not finish", text)
                    .await
            }
            CiStatus::Success { url } => {
                let evidence = match self.ports.code.ci_tests(repo, &sha).await? {
                    Ok(cases) => {
                        let acceptance = self.policy(repo).await?.acceptance(n);
                        check_accept_evidence(&acceptance, &a.test_files, &cases)
                    }
                    Err(why) => Err(format!(
                        "CI is green, but there is no evidence that a test ran: {why}."
                    )),
                };
                if let Err(why) = evidence {
                    return self
                        .retry_or_raise(a, n, state::READY, "Accept rejected", why)
                        .await;
                }
                a.ci_url = Some(url);
                self.open_pr(a, repo, f).await?;
                a.state = state::GREEN.into();
                Ok(Outcome::Advanced)
            }
            CiStatus::Failure { url, failed, log } => {
                let text = failure_text(&failed, &log);
                let acceptance = self.policy(repo).await?.acceptance(n);
                let outside: Vec<String> = failed
                    .iter()
                    .filter(|t| !acceptance.owns(&t.classname))
                    .map(|t| testid::test_id(&t.classname, &t.name))
                    .collect();
                if failed.is_empty() || !outside.is_empty() {
                    // CI is red, but not on a scenario: a test file that is not collected, a
                    // syntax error, or a test of the stories that now fails. A rejected result.
                    let why = if failed.is_empty() {
                        "CI is red and names no failing test: an acceptance test file does not \
                         run (it is not collected, or fails to import)."
                            .to_owned()
                    } else {
                        format!(
                            "CI is red on tests outside {}: {}.",
                            acceptance.path,
                            outside.join(", ")
                        )
                    };
                    return self
                        .retry_or_raise(
                            a,
                            n,
                            state::READY,
                            "Accept rejected",
                            format!("{why}\n\n{text}"),
                        )
                        .await;
                }
                // A red scenario is a finding (G4 Q2, SYS-49).
                a.ci_url = Some(url);
                if a.red_rounds > 0 {
                    let text = format!(
                        "The acceptance tests are red again after the bugs were fixed.\n\n{text}"
                    );
                    return self
                        .raise(a, n, state::READY, "an acceptance test is red again", text)
                        .await;
                }
                self.open_bugs(a, repo, f, &failed, &log).await
            }
        }
    }

    /// SYS-49: one `bug` issue per failing test, unless an open one carries its marker already.
    async fn open_bugs(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
        failed: &[FailedTest],
        log: &str,
    ) -> Result<Outcome> {
        let n = f.issue_number;
        let tests: BTreeMap<String, &FailedTest> = failed
            .iter()
            .map(|t| (testid::test_id(&t.classname, &t.name), t))
            .collect();
        let path = format!("docs/features/{n}/feature.md");
        let demo = self
            .ports
            .code
            .read_file(repo, &repo.default_branch, &path)
            .await?
            .as_deref()
            .and_then(acceptance_demo)
            .unwrap_or_default();
        let open = self.forge.open_bugs(repo).await?;
        let mut issues = Vec::new();
        for (test, failure) in tests {
            let marker = bug_marker(n, &test);
            if let Some(i) = open.iter().find(|i| i.body.contains(&marker)) {
                issues.push(i.number);
                continue;
            }
            let output = if failure.message.is_empty() && failure.details.is_empty() {
                tail(log)
            } else {
                tail(&format!("{}\n{}", failure.message, failure.details))
            };
            let body = format!(
                "An acceptance test of feature #{n} \"{}\" is red: the default branch does not \
                 do what the scenario says.\n\n\
                 Test: `{test}`, on the unmerged branch `{}` at {} (CI: {}). Show the bug with a \
                 test of your own on the default branch.\n\n\
                 The feature's scenarios; the test is named after the one it covers:\n\n{demo}\n\n\
                 Test output:\n\n```\n{output}\n```\n\n{marker}\n",
                f.title,
                branch(n),
                a.head_sha.as_deref().unwrap_or("?"),
                a.ci_url.as_deref().unwrap_or("?"),
            );
            let title = format!("Acceptance test of feature #{n} is red: {test}");
            issues.push(self.forge.create_bug(repo, &title, &body).await?);
        }
        a.detail = format!("waits for the bug issues {}", numbers(&issues));
        a.bug_issues = issues;
        a.red_rounds += 1;
        a.state = state::FIXING.into();
        // The next pass looks: a new issue may not show in the forge's list at once.
        Ok(Outcome::Waiting)
    }

    // fixing: wait until the bug lane has ended every bug of this round, then run Accept again.
    // All it needs is in `accepts` and `bugs`, so a restart of the daemon changes nothing.
    async fn fixing(&self, a: &mut AcceptRow, repo: &RepoRef, n: i32) -> Result<Outcome> {
        // A bug the lane has not taken in yet has no row: it is not done.
        let bugs: Vec<(i32, String, bool)> = sqlx::query_as(
            "select issue_number, state, coalesce(detail = 'dropped' \
                    or (resume_state is null and detail like 'dropped: %'), false) \
             from bugs where repo_id = $1 and issue_number = any($2)",
        )
        .bind(repo.id)
        .bind(&a.bug_issues)
        .fetch_all(&self.pool)
        .await?;
        let mut dropped = Vec::new();
        let mut open = None;
        for issue in &a.bug_issues {
            match bugs.iter().find(|b| b.0 == *issue) {
                Some((_, s, _)) if s == "done" => {}
                Some((_, s, true)) if s == "exception" => dropped.push(*issue),
                Some(_) => return Ok(Outcome::Waiting),
                None => {
                    if open.is_none() {
                        open = Some(self.forge.open_bugs(repo).await?);
                    }
                    if open.iter().flatten().any(|i| i.number == *issue) {
                        return Ok(Outcome::Waiting);
                    }
                    // Closed before the bug lane took it in: it never will.
                    dropped.push(*issue);
                }
            }
        }
        if !dropped.is_empty() {
            let text = format!(
                "The bug {} was dropped, so its acceptance test stays red. Close the issue \
                 before `retry`: while it is open, a red test opens no new one.",
                numbers(&dropped)
            );
            return self
                .raise(a, n, state::READY, "a bug was dropped", text)
                .await;
        }
        a.detail.clear();
        a.retries = 0;
        a.input = None;
        a.state = state::READY.into();
        Ok(Outcome::Advanced)
    }

    /// The pull request of `accept/<n>` into the default branch.
    async fn open_pr(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<()> {
        if a.pr_number.is_some() {
            return Ok(());
        }
        let n = f.issue_number;
        let br = a.branch.clone().context("green without branch")?;
        let body = self.pr_description(a, repo, f).await?;
        let pr = self
            .ports
            .code
            .open_pr(repo, &br, &format!("Accept {n}: {}", f.title), &body)
            .await?;
        // Persist at once: a crash after this must not open a second PR.
        a.pr_number = Some(pr);
        save(&self.pool, a).await?;
        Ok(())
    }

    /// The description of the pull request of `accept/<n>`, from the handoff on the branch.
    async fn pr_description(
        &self,
        a: &AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<String> {
        let n = f.issue_number;
        let br = a.branch.clone().context("a pull request without branch")?;
        let top = format!(
            "Acceptance tests of feature #{n} \"{}\", written from its acceptance demo without \
             the story tests.\n\n\
             Proof: {} (CI passes) {}\n\
             Files: {}\n",
            f.title,
            a.head_sha.as_deref().unwrap_or("?"),
            a.ci_url.as_deref().unwrap_or(""),
            a.test_files.join(", ")
        );
        let hp = handoff_path(n);
        let handoffs: Vec<(String, String)> = self
            .ports
            .code
            .read_file(repo, &br, &hp)
            .await?
            .map(|t| (hp.clone(), t))
            .into_iter()
            .collect();
        let run = handoff::last_run(&self.pool, Work::Feature, a.feature_id, Step::Accept).await;
        let line = handoff::run_line(Step::Accept, run);
        Ok(match self.ports.code.branch_commits(repo, &br).await {
            Ok(commits) => handoff::pr_body(&top, &line, &commits, &handoffs),
            Err(e) => {
                eprintln!("b42: brief of accept {n}: {e:#}");
                top
            }
        })
    }

    // green: put the pull request into the merge queue.
    async fn enqueue(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &feature_store::Feature,
    ) -> Result<Outcome> {
        if self.held(a, repo, f).await? {
            return Ok(Outcome::Waiting);
        }
        let pr = a.pr_number.context("green without a pull request")?;
        let br = a.branch.clone().context("green without branch")?;
        a.queue_entry_id = Some(self.ports.queue.enqueue(repo, pr, &br).await?);
        a.retries = 0;
        a.input = None;
        a.state = state::QUEUED.into();
        // Persist at once: a crash after this must not queue a second entry.
        save(&self.pool, a).await?;
        Ok(Outcome::Advanced)
    }

    // queued: wait for the queue; when merged and `main` is green the feature is `accepted`
    // (SYS-48).
    async fn queued(
        &self,
        a: &mut AcceptRow,
        repo: &RepoRef,
        f: &mut feature_store::Feature,
    ) -> Result<Outcome> {
        let n = f.issue_number;
        let Some(id) = a.queue_entry_id else {
            return self.enqueue(a, repo, f).await;
        };
        let e = self.ports.queue.entry(id).await?;
        match e.state {
            // SYS-62: the owner's note is the Accept step's new input.
            QueueState::SentBack => {
                a.queue_entry_id = None;
                a.input = Some(sent_back(&e.detail));
                a.retries = 0;
                a.state = state::READY.into();
                Ok(Outcome::Advanced)
            }
            QueueState::Dropped => {
                if let Some(br) = &a.branch {
                    self.ports.host.delete_branch(repo, br).await?;
                }
                a.state = state::DROPPED.into();
                Ok(Outcome::Stopped)
            }
            QueueState::Queued | QueueState::Updating | QueueState::Checking => {
                Ok(Outcome::Waiting)
            }
            QueueState::Merged => {
                let pr = a.pr_number.context("queued without a pull request")?;
                let Some(sha) = self.ports.code.pr_merge_sha(repo, pr).await? else {
                    return Ok(Outcome::Waiting);
                };
                let policy = self.policy(repo).await?;
                let status = self.ports.code.main_ci_status(repo, &sha).await?;
                if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
                    ci_outage::ran(&self.pool, repo.id, &sha).await?;
                }
                match status {
                    CiStatus::NotStarted { url, reason } => {
                        self.ci_not_started(a, repo, &sha, &url, &reason).await
                    }
                    CiStatus::Pending => Ok(Outcome::Waiting),
                    CiStatus::Success { .. } => self.accepted(a, f, sha).await,
                    // Owner decision 2026-12-25: a bug, not an exception. The monitor opens it
                    // (SYS-54); the feature is accepted once `main` is green again.
                    CiStatus::Failure { failed, .. }
                        if failed.iter().any(|t| policy.is_acceptance(&t.classname)) =>
                    {
                        let head = &repo.default_branch;
                        match self.ports.code.main_ci_status(repo, head).await? {
                            CiStatus::Success { .. } => self.accepted(a, f, sha).await,
                            _ => {
                                a.detail = format!(
                                    "an acceptance test is red on {head} at {sha}: waits for the \
                                     monitor's bug"
                                );
                                a.merge_sha = Some(sha);
                                Ok(Outcome::Waiting)
                            }
                        }
                    }
                    other => {
                        let text = format!(
                            "CI on {} at {sha} is not green after the acceptance tests merged: \
                             {other:?}",
                            repo.default_branch
                        );
                        a.merge_sha = Some(sha);
                        self.raise(a, n, state::QUEUED, "CI on main is red", text)
                            .await
                    }
                }
            }
            QueueState::Failed | QueueState::Cancelled => {
                let text = format!("The merge queue ended {:?}: {}", e.state, e.detail);
                a.queue_entry_id = None;
                // Owner decision 2026-12-25: one second entry by itself, then the owner.
                if a.queue_retries < 1 {
                    a.queue_retries += 1;
                    a.state = state::GREEN.into();
                    return Ok(Outcome::Advanced);
                }
                self.raise(a, n, state::QUEUED, "Merge queue failed", text)
                    .await
            }
        }
    }

    async fn accepted(
        &self,
        a: &mut AcceptRow,
        f: &mut feature_store::Feature,
        merge_sha: String,
    ) -> Result<Outcome> {
        a.merge_sha = Some(merge_sha);
        a.detail.clear();
        a.state = state::ACCEPTED.into();
        f.detail.clear();
        f.transition(State::Accepted)?;
        feature_store::save(&self.pool, f).await?;
        Ok(Outcome::Stopped)
    }

    // exception: wait for the owner's answer.
    async fn exception(&self, a: &mut AcceptRow, repo: &RepoRef, n: i32) -> Result<Outcome> {
        let item = a.inbox_item_id.context("exception without inbox item")?;
        let Some(ans) = read_answer(self.ports.inbox.as_ref(), &self.pool, item).await? else {
            return Ok(Outcome::Waiting);
        };
        match ans.option.as_str() {
            RETRY => {
                let resume = a.resume_state.take().unwrap_or_else(|| state::READY.into());
                let detail = std::mem::take(&mut a.detail);
                let text = ans.retry_input(detail);
                // `queued` keeps its entry: a merged one is read again, so only CI on `main` is
                // checked anew (the failed-entry path has cleared it already).
                // Only the step reads the text; the queue state needs none.
                a.input = (resume == state::READY).then_some(text);
                a.retries = 0;
                a.queue_retries = 0;
                a.red_rounds = 0;
                a.inbox_item_id = None;
                a.state = resume;
                Ok(Outcome::Advanced)
            }
            DROP => {
                if let Some(pr) = a.pr_number {
                    self.ports
                        .host
                        .close_pr(repo, pr, "Dropped by the owner.")
                        .await?;
                }
                if let Some(br) = &a.branch {
                    self.ports.host.delete_branch(repo, br).await?;
                }
                a.resume_state = None;
                a.inbox_item_id = None;
                a.state = state::DROPPED.into();
                Ok(Outcome::Stopped)
            }
            other => anyhow::bail!("unknown answer {other:?} to the acceptance exception of #{n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    fn policy() -> Policy {
        Policy::from_toml(Some("never = [\"tests/acceptance/3/secret/**\"]")).unwrap()
    }

    #[test]
    fn sys47_only_the_acceptance_folder_passes() {
        let c = commit("m", &[("tests/acceptance/3/test_csv.py", &["x"])]);
        assert!(check_accept_paths(&policy(), 3, &[c]).is_ok());
        let c = commit(
            "m",
            &[
                ("tests/acceptance/3/test_csv.py", &["x"]),
                ("src/export/csv.py", &["x"]),
                ("tests/acceptance/4/test_x.py", &["x"]),
                ("tests/acceptance/3/secret/k.py", &["x"]),
            ],
        );
        let e = check_accept_paths(&policy(), 3, &[c]).unwrap_err();
        assert!(
            e.contains("never to change: tests/acceptance/3/secret/k.py"),
            "{e}"
        );
        assert!(
            e.contains("src/export/csv.py, tests/acceptance/4/test_x.py"),
            "{e}"
        );
        let e = check_accept_paths(&policy(), 3, &[commit("m", &[])]).unwrap_err();
        assert!(e.contains("no acceptance test"), "{e}");
    }

    #[test]
    fn sys47_evidence_is_a_passed_test_in_every_test_file_of_the_folder() {
        let case = |classname: &str, outcome| TestCase {
            classname: classname.into(),
            name: "test_a".into(),
            outcome,
        };
        let files: Vec<String> = [
            "tests/acceptance/3/conftest.py",
            "tests/acceptance/3/test_a.py",
            "tests/acceptance/3/b_test.py",
        ]
        .map(String::from)
        .into();
        // A class in the file and a skipped sibling of a passed test are fine; a helper file
        // needs no test.
        let mut cases = vec![
            case("tests.acceptance.3.test_a.TestX", TestOutcome::Passed),
            case("tests.acceptance.3.test_a", TestOutcome::Skipped),
            case("tests.acceptance.3.b_test", TestOutcome::Passed),
        ];
        let acc = policy().acceptance(3);
        assert_eq!(check_accept_evidence(&acc, &files, &cases), Ok(()));
        cases.pop();
        let e = check_accept_evidence(&acc, &files, &cases).unwrap_err();
        assert!(
            e.ends_with("passed in: tests/acceptance/3/b_test.py."),
            "{e}"
        );
        // Another feature's acceptance tests are no evidence.
        let other = [case("tests.acceptance.33.test_a", TestOutcome::Passed)];
        assert!(check_accept_evidence(&acc, &[], &other).is_err());
        // A Rust crate: one file per feature, one test binary.
        let rust = Policy::from_toml(Some("acceptance = \"crates/a/tests/f<n>.rs\""))
            .unwrap()
            .acceptance(3);
        let files = ["crates/a/tests/f3.rs".to_string()];
        let c = commit("m", &[("crates/a/tests/f3.rs", &["x"])]);
        assert!(
            check_accept_paths(
                &Policy::from_toml(Some("acceptance = \"crates/a/tests/f<n>.rs\"")).unwrap(),
                3,
                &[c]
            )
            .is_ok()
        );
        let ran = [case("a::f3", TestOutcome::Passed)];
        assert_eq!(check_accept_evidence(&rust, &files, &ran), Ok(()));
        let ran = [case("a::f33", TestOutcome::Passed)];
        assert!(check_accept_evidence(&rust, &files, &ran).is_err());
    }

    #[test]
    fn the_demo_is_the_section_of_the_feature_document() {
        let md = "# F\n## Vision\nv\n## Acceptance demo\nGiven a\nWhen b\nThen c\n\n## Notes\nn\n";
        assert_eq!(
            acceptance_demo(md).unwrap(),
            "## Acceptance demo\nGiven a\nWhen b\nThen c"
        );
        assert!(acceptance_demo("# F\n## Acceptance demo\n\n## Notes\nn").is_none());
        assert!(acceptance_demo("# F\n").is_none());
    }

    #[test]
    fn sys47_an_acceptance_file_is_not_called_a_folder() {
        let rust = Policy::from_toml(Some("acceptance = \"crates/a/tests/f<n>.rs\"")).unwrap();
        let (p, _) = accept_prompt(3, "Export", "d", &rust, None);
        assert!(p.contains("Acceptance test file (the only place"), "{p}");
        let (p, _) = accept_prompt(3, "Export", "d", &policy(), None);
        assert!(p.contains("Acceptance test folder (the only place"), "{p}");
        let e = check_accept_paths(&rust, 3, &[commit("m", &[("a.rs", &["x"])])]).unwrap_err();
        assert!(e.contains("acceptance file (crates/a/tests/f3.rs)"), "{e}");
    }

    #[test]
    fn sys47_the_pack_holds_the_demo_and_no_story_test() {
        let (p, pack) = accept_prompt(3, "Export", "## Acceptance demo\nGiven a", &policy(), None);
        assert!(p.contains("tests/acceptance/3/") && p.contains("`Accept 3: Export`"));
        assert!(p.contains("Do not read, copy or reuse the story tests"));
        let names: Vec<&str> = pack.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["00-acceptance-demo.md", "10-test-command.txt"]);
        let (p, pack) = accept_prompt(3, "Export", "d", &policy(), Some("no"));
        assert!(p.contains("Your previous attempt was rejected"));
        assert_eq!(pack.len(), 3);
        assert_eq!(handoff_path(3), "docs/features/3/handoffs/accept.md");
        assert_eq!(branch(3), "accept/3");
    }
}
