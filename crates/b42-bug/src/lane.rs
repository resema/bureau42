//! Intake and the deterministic `tick` state machine of one bug (SYS-1 to
//! SYS-9). A tick does at most one step of work, writes the result to
//! `bugs`, and never blocks on an external wait: waits are polls.

use crate::ci_outage;
use crate::handoff::{self, Work};
use crate::policy::{self, FixVerdict, Policy};
use crate::ports::*;
use crate::prompts;
use crate::question;
use crate::store::{self, Bug, State};
use crate::testid;
use anyhow::{Context, Result};
use b42_auto::classify::{Case, Thing};
use b42_auto::undo::{Containers, MergedPull, Revert, Reverter, Work as UndoWork};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What a fix does to test files under a note that asks for a test.
#[derive(Default)]
struct RequestedTests {
    /// The changed test files the note allows.
    allowed: Vec<String>,
    /// Those of them that are new on the branch.
    new: Vec<String>,
    /// One of the allowed files gains lines.
    adds_lines: bool,
}

/// The five ports of the lane.
#[derive(Clone)]
pub struct Ports {
    pub forge: Arc<dyn IssueForge>,
    pub code: Arc<dyn CodeHost>,
    pub runner: Arc<dyn StepRunner>,
    pub queue: Arc<dyn Queue>,
    pub inbox: Arc<dyn Inbox>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// An external wait (CI, queue, owner answer) is not over yet.
    Waiting,
    /// The bug moved or did work; tick again.
    Advanced,
    /// Nothing more will happen: done, or dropped.
    Stopped,
}

pub struct Lane {
    pool: PgPool,
    ports: Ports,
    /// Time source; tests replace it to drive the CI timeout.
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    /// When each (bug, commit) was first seen waiting for CI. Lost on a
    /// restart, which only restarts the wait.
    ci_waits: Mutex<HashMap<(i64, String), Instant>>,
    /// Without it the lane carries out no undo.
    undo: Option<Arc<dyn Undo>>,
}

/// What `bugs.input` holds from before an undo stops anything until the bug is rewound, so
/// that a rewind that failed or was cut off is done by a later tick.
const UNDOING: &str = "undo of decision ";

/// The undo port as the shared `carry` takes it.
struct UndoOf<'a> {
    port: &'a dyn Undo,
    repo: &'a RepoRef,
}

impl Reverter for UndoOf<'_> {
    async fn revert(&self, decision: i64, merged: &[MergedPull]) -> Result<Revert> {
        self.port.revert(self.repo, decision, merged).await
    }
}

impl Containers for UndoOf<'_> {
    async fn remove(&self, container: &str) -> Result<()> {
        self.port.remove_container(container).await
    }
}

/// The part of `text` between `before` and `after`.
fn between<'a>(text: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let rest = text.split_once(before)?.1;
    Some(rest.split_once(after)?.0)
}

const RETRY: &str = "retry";
const DROP: &str = "drop";
const DROPPED: &str = "dropped";
const SEND_BACK: &str = "send back";
/// Run the failed CI of the merge commit again (bug #448).
const RERUN: &str = "rerun";
/// What `bugs.input` starts with after `rerun`. The failure that was answered follows until CI
/// is seen pending: until then the same failure is the old result, not the rerun's.
const RERUNNING: &str = "rerun of main's CI\n";

/// The text of a red CI on the default branch at the merge commit.
fn main_failure(merge: &str, failed: &[FailedTest], log: &str) -> String {
    format!(
        "CI on main failed at {merge}.\n\n{}",
        failure_text(failed, log)
    )
}

/// What a fix changed: the commit subjects and the files, for the note that closes the issue.
fn fix_summary(commits: &[CommitInfo]) -> String {
    let subjects: Vec<&str> = commits
        .iter()
        .map(|c| c.message.lines().next().unwrap_or("").trim())
        .collect();
    let mut files: Vec<&str> = commits
        .iter()
        .flat_map(|c| c.files.iter().map(String::as_str))
        .collect();
    files.sort_unstable();
    files.dedup();
    format!(
        "The fix: {}. Files changed: {}.",
        subjects.join("; "),
        files.join(", ")
    )
}

/// The input of a retried step: the error text, then the answer's note and author. bureau42 is
/// named even without a note: its decision number makes the input new (SYS-9).
fn retry_input(detail: String, answer: &Answer) -> String {
    let note = answer.note.as_deref().filter(|n| !n.trim().is_empty());
    let words = &answer.author.words;
    match (answer.author.unconfirmed, note) {
        (true, Some(note)) => format!("{detail}\n\nRetry answered by {words}. Note:\n{note}"),
        (true, None) => format!("{detail}\n\nRetry answered by {words}."),
        (false, Some(note)) => format!("{detail}\n\nOwner's note:\n{note}"),
        (false, None) => detail,
    }
}

/// The note of a send-back, when it asks for a test (SYS-62).
fn test_request(bug: &Bug) -> Option<&str> {
    bug.owner_note
        .as_deref()
        .filter(|n| policy::asks_for_test(n))
}

/// The text a failed CI run feeds back: the log tail, else the test messages.
fn failure_text(failed: &[FailedTest], log: &str) -> String {
    if !log.trim().is_empty() {
        return prompts::tail(log);
    }
    failed
        .iter()
        .map(|f| format!("{}::{}: {}\n{}", f.classname, f.name, f.message, f.details))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Lane {
    pub fn new(pool: PgPool, ports: Ports) -> Lane {
        Lane {
            pool,
            ports,
            now: Arc::new(Instant::now),
            ci_waits: Mutex::new(HashMap::new()),
            undo: None,
        }
    }

    /// Replace the time source (tests).
    pub fn with_clock(mut self, now: Arc<dyn Fn() -> Instant + Send + Sync>) -> Lane {
        self.now = now;
        self
    }

    /// The port an open undo is carried out with (F179).
    pub fn with_undo(mut self, undo: Arc<dyn Undo>) -> Lane {
        self.undo = Some(undo);
        self
    }

    pub fn has_undo(&self) -> bool {
        self.undo.is_some()
    }

    /// The lane's code host, for a port built beside it.
    pub fn code(&self) -> Arc<dyn CodeHost> {
        self.ports.code.clone()
    }

    /// Carry out the bug's open undo in place of its tick (ADR-0034); `None` when there is
    /// none.
    async fn undo_tick(
        &self,
        undo: &dyn Undo,
        bug: &mut Bug,
        repo: &RepoRef,
    ) -> Result<Option<Outcome>> {
        let marked = bug
            .input
            .as_deref()
            .and_then(|i| i.strip_prefix(UNDOING))
            .and_then(|n| n.parse::<i64>().ok());
        let decision = match marked {
            Some(decision) => decision,
            None => match b42_auto::undo::open(&self.pool, &Thing::Bug(bug.id)).await? {
                Some(decision) => decision,
                None => return Ok(None),
            },
        };
        let mut state = self.undo_state(decision).await?;
        if matches!(state.as_str(), "requested" | "reverting") {
            // The queue may have merged with the merge commit not yet recorded.
            if bug.merge_sha.is_none()
                && let (Some(id), Some(pr)) = (bug.queue_entry_id, bug.pr_number)
                && self.ports.queue.entry(id).await?.state == QueueState::Merged
            {
                match self.ports.code.pr_merge_sha(repo, pr).await? {
                    Some(sha) => bug.merge_sha = Some(sha),
                    None => return Ok(Some(Outcome::Waiting)),
                }
            }
            bug.input = Some(format!("{UNDOING}{decision}"));
            store::save(&self.pool, bug).await?;
            let running: Option<i64> = sqlx::query_scalar(
                "select id from step_runs where bug_id = $1 and status = 'running'
                 order by id desc limit 1",
            )
            .bind(bug.id)
            .fetch_optional(&self.pool)
            .await?;
            let work = UndoWork {
                queue_entry: bug.queue_entry_id,
                items: bug.inbox_item_id.into_iter().collect(),
                container: running.map(|id| id.to_string()),
                merged: match (bug.pr_number, &bug.merge_sha) {
                    (Some(number), Some(sha)) => vec![MergedPull {
                        number,
                        sha: sha.clone(),
                    }],
                    _ => Vec::new(),
                },
            };
            let port = UndoOf { port: undo, repo };
            b42_auto::undo::carry(&self.pool, repo.id, decision, &work, &port, &port).await?;
            state = self.undo_state(decision).await?;
        }
        match state.as_str() {
            "done" => self.rewind(undo, bug, repo, decision).await?,
            // The owner finishes by hand; the Inbox says so.
            "failed" => bug.input = None,
            _ => return Ok(Some(Outcome::Waiting)),
        }
        store::save(&self.pool, bug).await?;
        Ok(Some(Outcome::Advanced))
    }

    async fn undo_state(&self, decision: i64) -> Result<String> {
        sqlx::query_scalar("select state from auto_undos where decision = $1")
            .bind(decision)
            .fetch_one(&self.pool)
            .await
            .context("cannot read the undo request")
    }

    /// Take the bug back to where the undone decision's question is asked.
    async fn rewind(
        &self,
        undo: &dyn Undo,
        bug: &mut Bug,
        repo: &RepoRef,
        decision: i64,
    ) -> Result<()> {
        let (case, answer, head, asked): (String, String, Option<String>, String) = sqlx::query_as(
            "select item_case, answer, head, asked from auto_decisions where number = $1",
        )
        .bind(decision)
        .fetch_one(&self.pool)
        .await
        .context("cannot read the undone decision")?;
        let retry = case == b42_auto::review::case_name(Case::Retry);
        // The exception as it was raised: its title, then its body.
        let (title, body) = asked.split_once("\n\n").unwrap_or((&asked, ""));
        let resume = between(body, "the work of the `", "` state ran").unwrap_or("red");
        let judged = if !retry {
            Some(head.context("the undone decision names no judged head")?)
        } else if resume == State::Recorded.as_str() {
            None
        } else {
            head.or_else(|| bug.red_sha.clone())
        };
        let merged = bug.merge_sha.clone();
        if merged.is_some() {
            undo.reopen_issue(repo, bug.issue_number).await?;
        }
        let mut new_head = None;
        let mut conflict = None;
        if let Some(judged) = &judged {
            if let Some(merge) = &merged {
                let fresh = format!("bug/{}-undo-{decision}", bug.issue_number);
                match undo.reapply(repo, judged, merge, &fresh).await? {
                    Ok(sha) => {
                        bug.branch = Some(fresh);
                        new_head = Some(sha);
                    }
                    Err(why) => conflict = Some(why),
                }
            } else if let Some(branch) = &bug.branch {
                undo.put_back(repo, branch, judged).await?;
                new_head = Some(judged.clone());
            }
        }
        if merged.is_some() {
            bug.pr_number = None;
        }
        bug.merge_sha = None;
        bug.queue_entry_id = None;
        bug.inbox_item_id = None;
        bug.resume_state = None;
        bug.retries = 0;
        bug.queue_retries = 0;
        bug.input = None;
        bug.green_ci_url = None;
        if answer == SEND_BACK {
            bug.owner_note = None;
            bug.owner_new_tests = Vec::new();
            bug.owner_test_added = false;
        }
        if let Some(why) = conflict {
            let text =
                format!("Undo of decision {decision}: the change does not apply again.\n\n{why}");
            self.raise_with(
                bug,
                State::Red,
                "undo needs manual completion",
                text,
                &[DROP],
            )
            .await?;
            return Ok(());
        }
        // Whether the judged head is the reproduce commit alone, with no fix on it.
        let only_red = judged == bug.red_sha;
        if judged.is_none() {
            bug.red_sha = None;
        } else if only_red {
            bug.red_sha = new_head.clone();
        }
        if retry {
            bug.green_sha = if only_red { None } else { new_head };
            let id = self
                .ports
                .inbox
                .raise_exception(
                    &format!("bug #{}", bug.issue_number),
                    title,
                    body,
                    &[RETRY, DROP],
                )
                .await?;
            bug.inbox_item_id = Some(id);
            bug.resume_state = Some(resume.into());
            bug.detail = between(body, "The error text:\n\n", "\n\nWhat each option does:")
                .unwrap_or_default()
                .into();
            bug.set_state(State::Exception);
        } else {
            bug.green_sha = new_head;
            // A fresh branch has to be proven green; the judged head was already.
            bug.set_state(if merged.is_some() {
                State::Fixing
            } else {
                State::Green
            });
        }
        Ok(())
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

    /// SYS-1: record every accepted open `bug` issue not yet known; returns how
    /// many were new. Safe to call repeatedly.
    pub async fn intake(&self, repo_id: i64) -> Result<usize> {
        let repo = self.repo(repo_id).await?;
        let mut new = 0;
        for i in self.ports.forge.intake_bugs(&repo).await? {
            if store::insert_new(&self.pool, repo.id, i.number, &i.title, &i.body).await? {
                new += 1;
            }
        }
        Ok(new)
    }

    /// Do the next unit of work for one bug.
    pub async fn tick(&self, bug_id: i64) -> Result<Outcome> {
        b42_store::unsaved::until_saved(self.tick_marked(bug_id)).await
    }

    async fn tick_marked(&self, bug_id: i64) -> Result<Outcome> {
        let mut bug = store::get(&self.pool, bug_id)
            .await?
            .with_context(|| format!("no bug {bug_id}"))?;
        let repo = self.repo(bug.repo_id).await?;
        if let Some(undo) = &self.undo
            && let Some(out) = self.undo_tick(&**undo, &mut bug, &repo).await?
        {
            return Ok(out);
        }
        if bug.state()? != State::Done
            && !bug.dropped()
            && self.close_if_issue_closed(&mut bug, &repo).await?
        {
            store::save(&self.pool, &bug).await?;
            return Ok(Outcome::Stopped);
        }
        let out = match bug.state()? {
            State::Recorded => self.reproduce(&mut bug, &repo).await?,
            State::Reproducing => self.check_red(&mut bug, &repo).await?,
            State::Red => self.fix(&mut bug, &repo).await?,
            State::Fixing => self.check_green(&mut bug, &repo).await?,
            State::Green => self.open_pr(&mut bug, &repo).await?,
            State::Queued => self.queued(&mut bug, &repo).await?,
            State::Done => Outcome::Stopped,
            State::Exception => self.exception(&mut bug, &repo).await?,
        };
        store::save(&self.pool, &bug).await?;
        Ok(out)
    }

    /// Bug #246: somebody else closed the issue, so no step runs for the bug any more: closed
    /// as completed it is `done`, else dropped. The detail says why.
    async fn close_if_issue_closed(&self, bug: &mut Bug, repo: &RepoRef) -> Result<bool> {
        // The lane's own fix is merged: the merge itself may close the issue, and CI on the
        // default branch is still to be judged.
        if bug.merge_sha.is_some() {
            return Ok(false);
        }
        let Some(closed) = self.ports.forge.closed_as(repo, bug.issue_number).await? else {
            return Ok(false);
        };
        if self.own_fix_merging(bug, repo).await? {
            return Ok(false);
        }
        let (state, detail) = match closed {
            Closed::Completed => (State::Done, "the issue was closed as completed"),
            Closed::NotPlanned => (
                State::Exception,
                "dropped: the issue was closed as not planned",
            ),
            Closed::Duplicate => (
                State::Exception,
                "dropped: the issue was closed as a duplicate",
            ),
        };
        bug.detail = detail.into();
        bug.input = None;
        bug.resume_state = None;
        bug.set_state(state);
        Ok(true)
    }

    /// Has the queue merged the bug's pull request, with the merge commit not yet recorded?
    async fn own_fix_merging(&self, bug: &Bug, repo: &RepoRef) -> Result<bool> {
        let (State::Queued, Some(id), Some(pr)) = (bug.state()?, bug.queue_entry_id, bug.pr_number)
        else {
            return Ok(false);
        };
        Ok(match self.ports.queue.entry(id).await?.state {
            QueueState::Merged => true,
            // The entry may lag behind the merge on GitHub.
            QueueState::Queued | QueueState::Updating | QueueState::Checking => {
                self.ports.code.pr_merge_sha(repo, pr).await?.is_some()
            }
            _ => false,
        })
    }

    fn issue(bug: &Bug) -> Issue {
        Issue {
            number: bug.issue_number,
            title: bug.title.clone(),
            body: bug.body.clone(),
        }
    }

    /// Stop the bug and raise an Inbox item (SYS-8). `resume` is where
    /// `retry` goes back to; `text` becomes that run's new input.
    async fn raise(
        &self,
        bug: &mut Bug,
        resume: State,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        self.raise_with(bug, resume, title, text, &[RETRY, DROP])
            .await
    }

    /// `raise` with the given options.
    async fn raise_with(
        &self,
        bug: &mut Bug,
        resume: State,
        title: &str,
        text: String,
        options: &[&str],
    ) -> Result<Outcome> {
        let n = bug.issue_number;
        let lines: String = options
            .iter()
            .map(|&o| {
                let does = match o {
                    RETRY => "run the step again with the error text above as new input",
                    RERUN => {
                        "run the failed CI on main again; the bug is done when CI is green. No \
                         step runs again"
                    }
                    _ => "leave the bug stopped, nothing more runs",
                };
                format!("- {o}: {does}\n")
            })
            .collect();
        let rerun = if bug.retries > 0 {
            " after one automatic rerun"
        } else {
            ""
        };
        let unmet = match test_request(bug) {
            Some(note) if !bug.owner_test_added && prompts::by_bureau42(note) => format!(
                "Not done: the pull request was sent back with a request for a test, and no \
                 pushed fix adds one. {note}\n\n"
            ),
            Some(note) if !bug.owner_test_added => format!(
                "Not done: you sent the pull request back with a request for a test, and no \
                 pushed fix adds one. Your note: {note}\n\n"
            ),
            _ => String::new(),
        };
        let body = format!(
            "Bug #{n} \"{}\" stopped.\n\n{unmet}\
             What happened: {title}.\n\n\
             What was tried: the work of the `{}` state ran{rerun}. The error text:\n\n{text}\n\n\
             What each option does:\n{lines}",
            bug.title,
            resume.as_str()
        );
        let id = self
            .ports
            .inbox
            .raise_exception(
                &format!("bug #{n}"),
                &format!("Bug #{n}: {title}"),
                &body,
                options,
            )
            .await?;
        bug.inbox_item_id = Some(id);
        bug.resume_state = Some(resume.as_str().into());
        bug.detail = text;
        bug.set_state(State::Exception);
        Ok(Outcome::Advanced)
    }

    /// One automatic retry per phase with `text` as new input, then an
    /// exception (SYS-6, SYS-8).
    async fn retry_or_raise(
        &self,
        bug: &mut Bug,
        resume: State,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        if bug.retries < 1 {
            bug.retries += 1;
            bug.input = Some(text);
            bug.set_state(resume);
            Ok(Outcome::Advanced)
        } else {
            self.raise(bug, resume, title, text).await
        }
    }

    async fn step_failed(
        &self,
        bug: &mut Bug,
        resume: State,
        step: Step,
        reason: FailReason,
        detail: String,
    ) -> Result<Outcome> {
        let title = match reason {
            FailReason::Budget => format!("{} step over budget", step.as_str()),
            FailReason::Timeout => format!("{} step timed out", step.as_str()),
            FailReason::SameInput => format!("{} step refused: same input", step.as_str()),
            FailReason::AgentError => format!("{} step failed", step.as_str()),
        };
        match reason {
            FailReason::AgentError => self.retry_or_raise(bug, resume, &title, detail).await,
            _ => self.raise(bug, resume, &title, detail).await,
        }
    }

    /// Has the wait for CI on `sha` run past the policy's `ci_timeout`? The
    /// first look starts the clock; an expired wait is forgotten.
    async fn ci_wait_expired(&self, bug: &Bug, repo: &RepoRef, sha: &str) -> Result<bool> {
        let timeout = self.policy(repo).await?.ci_timeout;
        let now = (self.now)();
        let first = {
            let mut waits = self.ci_waits.lock().unwrap();
            // An older commit of this bug is no longer waited on.
            waits.retain(|(id, s), _| *id != bug.id || s == sha);
            *waits.entry((bug.id, sha.to_string())).or_insert(now)
        };
        if now.saturating_duration_since(first) < timeout {
            return Ok(false);
        }
        self.ci_waits
            .lock()
            .unwrap()
            .remove(&(bug.id, sha.to_string()));
        Ok(true)
    }

    /// CI of `sha` is still pending (or no run exists yet): wait, until the
    /// policy's `ci_timeout` has passed since the first look, then raise an
    /// exception like the merge queue's "timed out waiting for checks".
    async fn ci_pending(
        &self,
        bug: &mut Bug,
        repo: &RepoRef,
        sha: &str,
        resume: State,
        what: &str,
    ) -> Result<Outcome> {
        if !self.ci_wait_expired(bug, repo, sha).await? {
            return Ok(Outcome::Waiting);
        }
        let text = format!("timed out waiting for CI on the {what} commit {sha}");
        self.raise(bug, resume, "CI did not finish", text).await
    }

    /// SYS-54: a bug for a red acceptance test is closed, without a fix, when CI at the head of
    /// the default branch is green and its report shows that test passed. Anything that cannot
    /// be read is not green. An Accept bug's test is on the unmerged `accept/<n>`: absent here.
    async fn close_if_green(&self, bug: &mut Bug, repo: &RepoRef) -> Result<bool> {
        let Some(test) = policy::marked_test(&bug.body) else {
            return Ok(false);
        };
        let (sha, url) = match self.green_at_head(repo, &test).await {
            Ok(Some(proof)) => proof,
            Ok(None) => return Ok(false),
            Err(e) => {
                eprintln!(
                    "b42: bug {}: cannot see whether {test} is green: {e:#}",
                    bug.id
                );
                return Ok(false);
            }
        };
        let comment = format!(
            "Closed without a fix: the acceptance test `{test}` is already green on `{}` at {} \
             (CI: {url}).",
            repo.default_branch,
            sha.chars().take(7).collect::<String>(),
        );
        self.ports
            .forge
            .close(repo, bug.issue_number, &comment)
            .await?;
        bug.detail = comment;
        bug.input = None;
        bug.set_state(State::Done);
        Ok(true)
    }

    /// The head of the default branch and its CI run, when `test` ran and passed there.
    async fn green_at_head(&self, repo: &RepoRef, test: &str) -> Result<Option<(String, String)>> {
        let sha = self.ports.code.main_head(repo).await?;
        let CiStatus::Success { url } = self.ports.code.main_ci_status(repo, &sha).await? else {
            return Ok(None);
        };
        let green = matches!(
            self.ports.code.ci_tests(repo, &sha).await?,
            Ok(cases) if policy::passed(&cases, test)
        );
        Ok(green.then_some((sha, url)))
    }

    /// The reproduce step did not show the bug: close it if its test is green already, else one
    /// rerun, then the exception.
    async fn cannot_reproduce(
        &self,
        bug: &mut Bug,
        repo: &RepoRef,
        text: String,
    ) -> Result<Outcome> {
        if self.close_if_green(bug, repo).await? {
            return Ok(Outcome::Stopped);
        }
        self.retry_or_raise(bug, State::Recorded, "cannot reproduce", text)
            .await
    }

    /// CI of `sha` did not start (#182): the step is not judged. Ask for CI again when due,
    /// tell the owner once, and wait; the CI timeout starts over when CI runs.
    async fn ci_not_started(
        &self,
        bug: &Bug,
        repo: &RepoRef,
        sha: &str,
        url: &str,
        reason: &str,
    ) -> Result<Outcome> {
        self.ci_waits
            .lock()
            .unwrap()
            .remove(&(bug.id, sha.to_string()));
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
                .raise_exception(&subject, &title, &body, ci_outage::OPTIONS)
                .await;
            if let Err(e) = raised {
                ci_outage::untell(&self.pool, repo.id).await?;
                return Err(e);
            }
        }
        Ok(Outcome::Waiting)
    }

    /// The gate of a step, of opening and of queueing the pull request (SYS-142): write the
    /// answered questions, then say whether one still holds the bug.
    async fn held(&self, bug: &Bug, repo: &RepoRef) -> Result<bool> {
        let work = question::Work::Bug(bug.id);
        let gate = question::gate(&self.pool, &*self.ports.code, repo, &work).await?;
        if gate.wrote
            && let (Some(pr), Some(branch)) = (bug.pr_number, &bug.branch)
            // Best effort: the answers are settled, so no later pass would come here again.
            && let Err(e) = self.describe(bug, repo, pr, branch).await
        {
            eprintln!("b42: brief of pull request #{pr}: {e:#}");
        }
        Ok(gate.held)
    }

    /// Add the owner's written answers to the pack of a step (SYS-143).
    async fn add_answers(&self, bug: &Bug, pack: &mut Vec<(String, String)>) -> Result<()> {
        let work = question::Work::Bug(bug.id);
        if let Some(answers) = question::answers(&self.pool, &work).await? {
            pack.push(("owner-answers.md".into(), answers));
        }
        Ok(())
    }

    /// After the push of an accepted handoff: save the bug, the handoff of `step` and its
    /// questions in one transaction, then show their toasts (SYS-141).
    async fn accept(&self, bug: &Bug, step: Step, path: &str, handoff: &str) -> Result<()> {
        // A text taken from the commits' added lines has lost the line end of the file.
        let handoff = &format!("{}\n", handoff.strip_suffix('\n').unwrap_or(handoff));
        let mut transaction = self.pool.begin().await?;
        store::save(&mut *transaction, bug).await?;
        store::set_handoff(&mut *transaction, bug.id, step.as_str(), handoff).await?;
        let items = question::record(
            &mut transaction,
            &question::Work::Bug(bug.id),
            step,
            bug.branch.as_deref(),
            path,
            handoff,
        )
        .await?;
        transaction.commit().await?;
        for item in items {
            // The item is in the Inbox already: a failed toast does not undo the step.
            if let Err(e) = self.ports.inbox.toast(item).await {
                eprintln!("b42: toast of inbox item {item}: {e:#}");
            }
        }
        Ok(())
    }

    /// What on `branch` Reproduce must not overwrite: an open pull request, or commits that
    /// are not an earlier attempt of its own. It knows its own by the subject its prompt asks
    /// for, and the daemon's commit of the owner's answers by its subject (ASSUMPTION).
    async fn foreign_work(
        &self,
        bug: &Bug,
        repo: &RepoRef,
        branch: &str,
    ) -> Result<Option<String>> {
        // Reproduce never runs again once the lane has opened its pull request, so an open
        // one is someone else's.
        let pr = self.ports.code.open_pr_of(repo, branch).await?;
        let own = format!("Reproduce #{}", bug.issue_number);
        let commits: Vec<String> = self
            .ports
            .code
            .branch_commits(repo, branch)
            .await?
            .iter()
            .filter_map(|c| {
                let subject = c.message.lines().next().unwrap_or("").trim();
                let mine = !c.merge
                    && (subject.starts_with("Owner answers: inbox item ")
                        || subject
                            .strip_prefix(&own)
                            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':')));
                (!mine).then(|| format!("- {subject}"))
            })
            .collect();
        let mut found = Vec::new();
        if let Some(pr) = pr {
            found.push(format!("Open pull request from {branch}: #{pr}."));
        }
        if !commits.is_empty() {
            found.push(format!(
                "Commits on {branch} that the lane did not make:\n{}",
                commits.join("\n")
            ));
        }
        if found.is_empty() {
            return Ok(None);
        }
        Ok(Some(format!(
            "{}\n\nNothing was pushed. To let the lane reproduce the bug on {branch}, keep what \
             you need on another branch, close the pull request if one is open, delete {branch} \
             and answer retry.",
            found.join("\n\n")
        )))
    }

    async fn keep_branch(&self, bug: &mut Bug, branch: &str, text: String) -> Result<Outcome> {
        let title = format!("{branch} holds work the lane did not make");
        self.raise(bug, State::Recorded, &title, text).await
    }

    // recorded: run `reproduce`, check the commit, push the branch.
    async fn reproduce(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        if self.close_if_green(bug, repo).await? {
            return Ok(Outcome::Stopped);
        }
        if self.held(bug, repo).await? {
            return Ok(Outcome::Waiting);
        }
        let branch = format!("bug/{}", bug.issue_number);
        // Before the run: a run whose result cannot be pushed is wasted.
        if let Some(text) = self.foreign_work(bug, repo, &branch).await? {
            return self.keep_branch(bug, &branch, text).await;
        }
        let policy = self.policy(repo).await?;
        let hpath = handoff::path(Work::Bug, bug.issue_number, Step::Reproduce)
            .expect("reproduce has a handoff");
        // Read before the text is taken: a failure here must leave no mark.
        let mut answers = Vec::new();
        self.add_answers(bug, &mut answers).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        // ADR-0065 decision 7: the prompt is built from what the statement that marks the
        // text read back.
        (bug.title, bug.body) = store::take_text(&self.pool, bug.id).await?;
        let (prompt, mut pack) =
            prompts::reproduce(&Self::issue(bug), &policy, bug.input.as_deref(), &hpath);
        pack.append(&mut answers);
        let run = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Reproduce,
                bug_id: bug.id,
                story_id: None,
                prompt,
                context_pack: pack,
                base_branch: repo.default_branch.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await;
        let res = match run {
            Ok(res) => res,
            Err(e) => {
                // The run's error goes on as it is: its caller tells a held window by type.
                if let Err(release) = store::release_text(&self.pool, bug.id).await {
                    eprintln!("b42: bug {}: {release:#}", bug.id);
                }
                return Err(e);
            }
        };
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(bug, State::Recorded, Step::Reproduce, reason, detail)
                .await;
        }
        // The handoff is the step's own output (SYS-32), not part of the red commit.
        let commits = handoff::strip(&res.commits, &hpath);
        let red = match policy::check_test_commit(&policy, &commits) {
            Ok(r) => r,
            Err(m) => {
                return self.cannot_reproduce(bug, repo, m).await;
            }
        };
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self.cannot_reproduce(bug, repo, m).await;
            }
        };
        // Again, as the run takes long. The branch may hold an earlier reproduce attempt:
        // only that is replaced.
        if let Some(text) = self.foreign_work(bug, repo, &branch).await? {
            return self.keep_branch(bug, &branch, text).await;
        }
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &branch, true)
            .await?;
        bug.branch = Some(branch);
        bug.base_sha = Some(res.base_sha);
        bug.red_sha = Some(sha);
        bug.repro_files = red.files;
        bug.repro_tests = Vec::new();
        bug.input = None;
        bug.set_state(State::Reproducing);
        self.accept(bug, Step::Reproduce, &hpath, &brief).await?;
        Ok(Outcome::Advanced)
    }

    // reproducing: wait for CI on the reproduce commit (red proof, SYS-3).
    async fn check_red(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        let sha = bug.red_sha.clone().context("reproducing without red_sha")?;
        let status = self.ports.code.ci_status(repo, &sha).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &sha).await?;
        }
        match status {
            CiStatus::NotStarted { url, reason } => {
                self.ci_not_started(bug, repo, &sha, &url, &reason).await
            }
            CiStatus::Pending => {
                self.ci_pending(bug, repo, &sha, State::Recorded, "reproduce")
                    .await
            }
            CiStatus::Success { .. } => {
                let m =
                    "CI is green on the reproduce commit: the new tests do not fail.".to_string();
                self.cannot_reproduce(bug, repo, m).await
            }
            CiStatus::Failure { url, failed, log } => {
                let text = failure_text(&failed, &log);
                if failed.is_empty() {
                    let mut m = policy::check_red_ci(&failed, &[], &[])
                        .err()
                        .unwrap_or_default();
                    // No stubs for a bug: its test calls code that is there.
                    if self.policy(repo).await?.stubs {
                        m.push_str(
                            " A test that does not compile leaves no report: call only what \
                             exists.",
                        );
                    }
                    return self
                        .cannot_reproduce(bug, repo, format!("{m}\n\n{text}"))
                        .await;
                }
                // What is new is what the report of the base commit does not have (SYS-3).
                let base_sha = bug
                    .base_sha
                    .clone()
                    .context("reproducing without base_sha")?;
                let base = match self.ports.code.test_report(repo, &base_sha).await? {
                    Report::Cases(c) => c,
                    Report::Pending => {
                        return self
                            .ci_pending(bug, repo, &base_sha, State::Recorded, "base")
                            .await;
                    }
                    Report::NotStarted { url, reason } => {
                        return self
                            .ci_not_started(bug, repo, &base_sha, &url, &reason)
                            .await;
                    }
                    Report::Missing(why) => {
                        let m = format!(
                            "there is no test report of the base commit {base_sha}, so no test \
                             can be told to be new: {why}"
                        );
                        return self
                            .raise(bug, State::Recorded, "no base test report", m)
                            .await;
                    }
                };
                ci_outage::ran(&self.pool, repo.id, &base_sha).await?;
                let head = match self.ports.code.test_report(repo, &sha).await? {
                    Report::Cases(c) => c,
                    Report::Pending => return Ok(Outcome::Waiting),
                    Report::NotStarted { url, reason } => {
                        return self.ci_not_started(bug, repo, &sha, &url, &reason).await;
                    }
                    Report::Missing(why) => {
                        let m = format!(
                            "there is no test report of the reproduce commit: {why}\n\n{text}"
                        );
                        return self.cannot_reproduce(bug, repo, m).await;
                    }
                };
                let added = testid::added(&head, &base);
                let verdict = match policy::marked_test(&bug.body) {
                    None => policy::check_red_ci(&failed, &[], &base),
                    // A bug for a red acceptance test: the default branch is red on it already,
                    // and maybe on other tests (SYS-54, ADR-0019).
                    Some(marked) => {
                        let known = store::marked_tests(&self.pool, bug.repo_id).await?;
                        policy::check_marked_red_ci(&failed, &known, &marked, &base)
                    }
                };
                let verdict = verdict.and_then(|ids| {
                    if added.is_empty() {
                        Err(
                            "The reproduce commit adds no test (its CI report has no test that \
                             the report of the base commit lacks)."
                                .into(),
                        )
                    } else {
                        Ok(ids)
                    }
                });
                match verdict {
                    Err(m) => {
                        let m = format!("{m}\n\n{text}");
                        self.cannot_reproduce(bug, repo, m).await
                    }
                    Ok(ids) => {
                        bug.repro_tests = added;
                        bug.red_ci_url = Some(url);
                        bug.failing_tests = ids;
                        bug.input = Some(text);
                        bug.retries = 0;
                        bug.set_state(State::Red);
                        Ok(Outcome::Advanced)
                    }
                }
            }
        }
    }

    // red: run `fix`, check the files, push.
    async fn fix(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        // Only while no fix is pushed: a bug in the middle of a fix or in the queue goes on.
        if bug.green_sha.is_none() && self.close_if_green(bug, repo).await? {
            return Ok(Outcome::Stopped);
        }
        if self.held(bug, repo).await? {
            return Ok(Outcome::Waiting);
        }
        let work = question::Work::Bug(bug.id);
        if let Some(change) = question::approved_test_change(&self.pool, &work).await? {
            return self.change_tests(bug, repo, change).await;
        }
        let policy = self.policy(repo).await?;
        let branch = bug.branch.clone().context("red without branch")?;
        let hpath =
            handoff::path(Work::Bug, bug.issue_number, Step::Fix).expect("fix has a handoff");
        let (mut prompt, mut pack) = prompts::fix(
            &Self::issue(bug),
            &policy,
            &bug.failing_tests,
            bug.input.as_deref().unwrap_or(""),
            &hpath,
        );
        // Kept apart from `input`, which a rejected fix or a red CI overwrites.
        if let Some(note) = &bug.owner_note {
            prompt.push_str(&prompts::send_back(note, &bug.repro_files));
            let file = if prompts::by_bureau42(note) {
                "auto-note.txt"
            } else {
                "owner-note.txt"
            };
            pack.push((file.into(), note.clone()));
        }
        self.add_answers(bug, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Fix,
                bug_id: bug.id,
                story_id: None,
                prompt,
                context_pack: pack,
                base_branch: branch.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(bug, State::Red, Step::Fix, reason, detail)
                .await;
        }
        let commits = handoff::strip(&res.commits, &hpath);
        let tests = match test_request(bug) {
            Some(_) => {
                self.requested_tests(bug, repo, &policy, &branch, &commits)
                    .await?
            }
            None => RequestedTests::default(),
        };
        match policy::check_fix_allowing(&policy, &commits, &bug.repro_files, &tests.allowed) {
            FixVerdict::Never(m) => {
                return self
                    .raise(bug, State::Red, "fix touches a never path", m)
                    .await;
            }
            FixVerdict::Reject(m) => {
                return self
                    .retry_or_raise(bug, State::Red, "fix rejected", m)
                    .await;
            }
            FixVerdict::Accept => {}
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(bug, State::Red, "fix rejected", m)
                    .await;
            }
        };
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &branch, false)
            .await?;
        bug.green_sha = Some(sha);
        bug.owner_test_added |= tests.adds_lines;
        bug.owner_new_tests.extend(tests.new);
        // What the fix changed, for the note that closes the issue.
        bug.detail = fix_summary(&commits);
        bug.input = None;
        bug.set_state(State::Fixing);
        self.accept(bug, Step::Fix, &hpath, &brief).await?;
        Ok(Outcome::Advanced)
    }

    /// Bug #366: Fix may not change tests, so an approved test change is a Reproduce run on
    /// the bug branch, limited to the files the approved questions name. It only adds to the
    /// branch; CI then judges it like a fix, and a red one gives Fix its input.
    async fn change_tests(
        &self,
        bug: &mut Bug,
        repo: &RepoRef,
        change: question::TestChange,
    ) -> Result<Outcome> {
        let policy = self.policy(repo).await?;
        let branch = bug.branch.clone().context("test change without branch")?;
        let hpath = handoff::path(Work::Bug, bug.issue_number, Step::Reproduce)
            .expect("reproduce has a handoff");
        let (prompt, mut pack) = prompts::test_change(
            &Self::issue(bug),
            &policy,
            &change.questions,
            &change.files,
            bug.input.as_deref().unwrap_or(""),
            &hpath,
        );
        self.add_answers(bug, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Reproduce,
                bug_id: bug.id,
                story_id: None,
                prompt,
                context_pack: pack,
                base_branch: branch.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(bug, State::Red, Step::Reproduce, reason, detail)
                .await;
        }
        let commits = handoff::strip(&res.commits, &hpath);
        let checked =
            policy::check_test_change(&policy, &commits, &change.files).and_then(|files| {
                handoff::read(&res.repo_dir, &res.commits, &hpath).map(|brief| (files, brief))
            });
        let (files, brief) = match checked {
            Ok(c) => c,
            Err(m) => {
                return self
                    .retry_or_raise(bug, State::Red, "test change rejected", m)
                    .await;
            }
        };
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &branch, false)
            .await?;
        // They are the bug's tests now: a later fix may not change them, a merge keeps them.
        for f in files {
            if !bug.repro_files.contains(&f) {
                bug.repro_files.push(f);
            }
        }
        bug.green_sha = Some(sha);
        bug.green_ci_url = None;
        bug.input = None;
        bug.retries = 0;
        bug.set_state(State::Fixing);
        self.accept(bug, Step::Reproduce, &hpath, &brief).await?;
        question::test_change_applied(&self.pool, &change.items).await?;
        Ok(Outcome::Advanced)
    }

    /// The test files a fix may change for a note that asks for a test: a new file, one an
    /// earlier fix created for the note, or one that only gains lines. Never a file of the
    /// reproduce commit.
    async fn requested_tests(
        &self,
        bug: &Bug,
        repo: &RepoRef,
        policy: &Policy,
        branch: &str,
        commits: &[CommitInfo],
    ) -> Result<RequestedTests> {
        let mut files: Vec<&String> = commits
            .iter()
            .flat_map(|c| c.files.iter().chain(c.removed.keys()))
            .filter(|f| policy.is_test_path(f) && !bug.repro_files.contains(f))
            .collect();
        files.sort_unstable();
        files.dedup();
        let mut tests = RequestedTests::default();
        for f in files {
            let adds = commits
                .iter()
                .any(|c| c.added.get(f).is_some_and(|l| !l.is_empty()));
            let removes = commits.iter().any(|c| c.removed.contains_key(f));
            if !bug.owner_new_tests.contains(f) {
                // The branch as it is before this fix is pushed.
                if self.ports.code.read_file(repo, branch, f).await?.is_none() {
                    tests.new.push(f.clone());
                } else if removes || !adds {
                    continue;
                }
            }
            tests.adds_lines |= adds;
            tests.allowed.push(f.clone());
        }
        Ok(tests)
    }

    /// Put at the top of the description, which the merge queue's Inbox item shows, that the
    /// owner's request for a test was not met; or take that line out again.
    async fn describe_again(&self, bug: &Bug, repo: &RepoRef, pr: i32, branch: &str) -> Result<()> {
        // Only a send-back can have left such a line in the description.
        if bug.owner_note.is_none() {
            return Ok(());
        }
        self.describe(bug, repo, pr, branch).await
    }

    /// Rebuild the description of the open pull request from what the branch holds now.
    async fn describe(&self, bug: &Bug, repo: &RepoRef, pr: i32, branch: &str) -> Result<()> {
        let mut top = self.proofs(bug);
        if let Some(note) = test_request(bug).filter(|_| !bug.owner_test_added) {
            // One line: the item shows only the first lines of the description.
            let note = note.split_whitespace().collect::<Vec<_>>().join(" ");
            let head = if prompts::by_bureau42(&note) {
                "**Not done: the send-back asked for a test, and the fix adds none.**"
            } else {
                "**Not done: you asked for a test, and the fix adds none.** Your note:"
            };
            top = format!("{head} {note}\n\n{top}");
        }
        let run = handoff::last_run(&self.pool, Work::Bug, bug.id, Step::Fix).await;
        let line = handoff::run_line(Step::Fix, run);
        let dir = handoff::dir(Work::Bug, bug.issue_number);
        let body = handoff::build_body(&*self.ports.code, repo, branch, &dir, &top, &line).await?;
        self.ports.code.edit_pr_body(repo, pr, &body).await
    }

    /// The top of the pull request's description.
    fn proofs(&self, bug: &Bug) -> String {
        format!(
            "Fixes the bug reported in #{}.\n\nRed proof: {} (CI fails only on the added tests: {}) {}\nGreen proof: {} (CI passes) {}\n",
            bug.issue_number,
            bug.red_sha.as_deref().unwrap_or("?"),
            bug.repro_tests.join(", "),
            bug.red_ci_url.as_deref().unwrap_or(""),
            bug.green_sha.as_deref().unwrap_or("?"),
            bug.green_ci_url.as_deref().unwrap_or(""),
        )
    }

    // fixing: wait for CI on the fix's head (green proof, SYS-5).
    async fn check_green(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        let sha = bug.green_sha.clone().context("fixing without green_sha")?;
        let status = self.ports.code.ci_status(repo, &sha).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &sha).await?;
        }
        match status {
            CiStatus::NotStarted { url, reason } => {
                self.ci_not_started(bug, repo, &sha, &url, &reason).await
            }
            CiStatus::Pending => self.ci_pending(bug, repo, &sha, State::Red, "fix").await,
            CiStatus::Success { url } => {
                bug.green_ci_url = Some(url);
                bug.set_state(State::Green);
                Ok(Outcome::Advanced)
            }
            CiStatus::Failure { failed, log, .. } => {
                let text = failure_text(&failed, &log);
                // A test change the fix asked for explains the red: no retry is used up, the
                // bug waits for the answer (bug #366).
                let work = question::Work::Bug(bug.id);
                if question::test_change_pending(&self.pool, &work).await? {
                    bug.input = Some(text);
                    bug.retries = 0;
                    bug.set_state(State::Red);
                    return Ok(Outcome::Advanced);
                }
                self.retry_or_raise(bug, State::Red, "CI is red after the fix", text)
                    .await
            }
        }
    }

    /// Bringing `main` into the bug branch did not work. `rerun`: one more try by itself may
    /// help. Else the owner gets an item that names the files in conflict; its `retry` merges
    /// again.
    async fn not_merged(
        &self,
        bug: &mut Bug,
        repo: &RepoRef,
        rerun: bool,
        text: String,
    ) -> Result<Outcome> {
        if rerun && bug.retries < 1 {
            bug.retries += 1;
            bug.input = Some(text);
            return Ok(Outcome::Advanced);
        }
        let branch = bug.branch.clone().context("queued without branch")?;
        let files = self
            .ports
            .code
            .conflict_files(repo, &branch)
            .await
            .unwrap_or_else(|e| {
                eprintln!("b42: conflicting files of {branch}: {e:#}");
                Vec::new()
            });
        let files = if files.is_empty() {
            "not known".to_string()
        } else {
            files.join(", ")
        };
        let text = format!(
            "Files in conflict with {}: {files}.\n\n{text}",
            repo.default_branch
        );
        self.raise(bug, State::Queued, "conflict with main not resolved", text)
            .await
    }

    // queued without a queue entry: the queue found a conflict. Run Fix as a merge of the
    // default branch into the bug branch and push it; CI proves it green before the pull
    // request is queued again (bug #205).
    async fn merge_main(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        if self.held(bug, repo).await? {
            return Ok(Outcome::Waiting);
        }
        let policy = self.policy(repo).await?;
        let branch = bug.branch.clone().context("queued without branch")?;
        let pr = bug.pr_number.context("queued without PR")?;
        let n = bug.issue_number;
        let [reproduce, fix, hpath] = [Step::Reproduce, Step::Fix, Step::Resolve]
            .map(|s| handoff::path(Work::Bug, n, s).expect("every step but Check has a handoff"));
        let (prompt, mut pack) = prompts::merge(
            &Self::issue(bug),
            &policy,
            &repo.default_branch,
            bug.input.as_deref().unwrap_or(""),
            &hpath,
        );
        self.add_answers(bug, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        // The step is Fix, not Resolve: the runner takes a Resolve run for a feature's.
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Fix,
                bug_id: bug.id,
                story_id: None,
                prompt,
                context_pack: pack,
                base_branch: branch.clone(),
                merge_branch: Some(repo.default_branch.clone()),
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            let rerun = reason == FailReason::AgentError;
            return self.not_merged(bug, repo, rerun, detail).await;
        }
        // The merge commit's files are its diff against the default branch: they hold the
        // earlier handoffs too.
        let commits = [&reproduce, &fix, &hpath]
            .into_iter()
            .fold(res.commits.clone(), |c, p| handoff::strip(&c, p));
        match policy::check_merge(
            &policy,
            &res.base_sha,
            res.merge_head.as_deref(),
            &commits,
            &bug.repro_files,
        ) {
            FixVerdict::Never(m) => return self.not_merged(bug, repo, false, m).await,
            FixVerdict::Reject(m) => return self.not_merged(bug, repo, true, m).await,
            FixVerdict::Accept => {}
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => return self.not_merged(bug, repo, true, m).await,
        };
        // A merge on top of the branch: only add, never force.
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &branch, false)
            .await?;
        bug.green_sha = Some(sha);
        bug.green_ci_url = None;
        bug.detail = fix_summary(&commits);
        bug.input = None;
        bug.retries = 0;
        bug.set_state(State::Fixing);
        // Recorded as Resolve: its answers belong to the handoff stored under that step.
        self.accept(bug, Step::Resolve, &hpath, &brief).await?;
        let run = handoff::last_run(&self.pool, Work::Bug, bug.id, Step::Fix).await;
        handoff::refresh(
            &*self.ports.code,
            repo,
            pr,
            &branch,
            &handoff::dir(Work::Bug, n),
            &self.proofs(bug),
            &handoff::run_line(Step::Fix, run),
        )
        .await;
        Ok(Outcome::Advanced)
    }

    // green: open the pull request and enqueue it (SYS-5).
    async fn open_pr(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        let branch = bug.branch.clone().context("green without branch")?;
        if self.held(bug, repo).await? {
            return Ok(Outcome::Waiting);
        }
        // Approved after a green fix: the change is still made before the pull request goes on.
        let work = question::Work::Bug(bug.id);
        if let Some(change) = question::approved_test_change(&self.pool, &work).await? {
            return self.change_tests(bug, repo, change).await;
        }
        let pr = match bug.pr_number {
            Some(pr) => {
                // Before it is queued again: the queue's item quotes the description.
                self.describe_again(bug, repo, pr, &branch).await?;
                pr
            }
            None => {
                let n = bug.issue_number;
                let top = self.proofs(bug);
                // SYS-32: the brief: the run line, the commits, each handoff in full.
                let run = handoff::last_run(&self.pool, Work::Bug, bug.id, Step::Fix).await;
                let line = handoff::run_line(Step::Fix, run);
                let dir = handoff::dir(Work::Bug, n);
                let body = handoff::build_body(&*self.ports.code, repo, &branch, &dir, &top, &line)
                    .await
                    .unwrap_or_else(|e| {
                        eprintln!("b42: brief of bug {n}: {e:#}");
                        top.clone()
                    });
                let pr = self
                    .ports
                    .code
                    .open_pr(repo, &branch, &format!("Fix #{n}: {}", bug.title), &body)
                    .await?;
                // Persist at once: a crash after this must not open a second PR.
                bug.pr_number = Some(pr);
                store::save(&self.pool, bug).await?;
                self.ports
                    .forge
                    .comment(repo, n, &format!("Fix proposed in #{pr}."))
                    .await?;
                pr
            }
        };
        bug.queue_entry_id = Some(self.ports.queue.enqueue(repo, pr, &branch).await?);
        bug.set_state(State::Queued);
        Ok(Outcome::Advanced)
    }

    /// Whether every failed test of CI on main is one the fix did not add or change: it is in
    /// the report of the commit before the merge (else of the reproduce base), and in no file
    /// of the pull request. What cannot be told is not untouched.
    async fn only_untouched_tests(
        &self,
        bug: &Bug,
        repo: &RepoRef,
        merge: &str,
        failed: &[FailedTest],
    ) -> Result<bool> {
        let Some(pr) = bug.pr_number else {
            return Ok(false);
        };
        if failed.is_empty() {
            return Ok(false);
        }
        let parent = self.ports.code.parent_sha(repo, merge).await?;
        let mut report = self.ports.code.test_report(repo, &parent).await?;
        if !matches!(report, Report::Cases(_))
            && let Some(base) = &bug.base_sha
        {
            report = self.ports.code.test_report(repo, base).await?;
        }
        let Report::Cases(before) = report else {
            return Ok(false);
        };
        let changed = self.ports.code.pr_files(repo, pr).await?;
        Ok(failed.iter().all(|t| {
            !t.classname.is_empty()
                && !testid::is_added(&t.classname, &t.name, &before)
                && !changed.iter().any(|f| testid::holds(f, &t.classname))
        }))
    }

    // queued: wait for the merge, then for CI on main, then close (SYS-6, SYS-7).
    async fn queued(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        if let Some(merge) = bug.merge_sha.clone() {
            let status = self.ports.code.main_ci_status(repo, &merge).await?;
            if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
                ci_outage::ran(&self.pool, repo.id, &merge).await?;
            }
            return match status {
                CiStatus::NotStarted { url, reason } => {
                    self.ci_not_started(bug, repo, &merge, &url, &reason).await
                }
                CiStatus::Pending => {
                    let rerun = bug
                        .input
                        .as_deref()
                        .is_some_and(|i| i.starts_with(RERUNNING));
                    if rerun {
                        // The rerun is on its way: the next failure is its own.
                        bug.input = Some(RERUNNING.into());
                    }
                    if !self.ci_wait_expired(bug, repo, &merge).await? {
                        return Ok(Outcome::Waiting);
                    }
                    bug.input = None;
                    // The fix is merged: no step to retry.
                    let text = format!("timed out waiting for CI on main at {merge}");
                    let options: &[&str] = if rerun { &[RERUN, DROP] } else { &[DROP] };
                    self.raise_with(bug, State::Red, "CI did not finish on main", text, options)
                        .await
                }
                CiStatus::Success { .. } => {
                    bug.input = None;
                    let comment = format!(
                        "Fixed (merged as {}, pull request #{}). {}{}",
                        merge.chars().take(7).collect::<String>(),
                        bug.pr_number.unwrap_or_default(),
                        bug.detail,
                        match test_request(bug) {
                            Some(note) if !bug.owner_test_added && prompts::by_bureau42(note) =>
                                " The test the send-back asked for was not added.",
                            Some(_) if !bug.owner_test_added =>
                                " The test the owner asked for was not added.",
                            _ => "",
                        }
                    );
                    self.ports
                        .forge
                        .close(repo, bug.issue_number, &comment)
                        .await?;
                    bug.set_state(State::Done);
                    Ok(Outcome::Stopped)
                }
                CiStatus::Failure { failed, log, .. } => {
                    let text = main_failure(&merge, &failed, &log);
                    let old = bug.input.as_deref().and_then(|i| i.strip_prefix(RERUNNING));
                    if old == Some(text.as_str())
                        && !self.ci_wait_expired(bug, repo, &merge).await?
                    {
                        return Ok(Outcome::Waiting);
                    }
                    // The fix is merged: running a step again makes no sense. CI may run
                    // again when the red is not on a test of the fix (bug #448).
                    let options: &[&str] = if self
                        .only_untouched_tests(bug, repo, &merge, &failed)
                        .await?
                    {
                        &[RERUN, DROP]
                    } else {
                        &[DROP]
                    };
                    bug.input = None;
                    self.raise_with(
                        bug,
                        State::Red,
                        "CI red on main after the merge",
                        text,
                        options,
                    )
                    .await
                }
            };
        }
        // No timeout for the queue-entry states below: waiting in line is
        // legitimate, and the merge queue times out its own checks.
        let Some(id) = bug.queue_entry_id else {
            return self.merge_main(bug, repo).await;
        };
        let e = self.ports.queue.entry(id).await?;
        match e.state {
            QueueState::Queued | QueueState::Updating | QueueState::Checking => {
                Ok(Outcome::Waiting)
            }
            QueueState::Merged => {
                let pr = bug.pr_number.context("queued without PR")?;
                match self.ports.code.pr_merge_sha(repo, pr).await? {
                    Some(sha) => {
                        bug.merge_sha = Some(sha);
                        Ok(Outcome::Advanced)
                    }
                    None => Ok(Outcome::Waiting),
                }
            }
            // The same head can only fail the same way: bring `main` in first (bug #205).
            QueueState::Failed if e.detail == QUEUE_CONFLICT => {
                let text = format!("The merge queue ended {:?}: {}", e.state, e.detail);
                bug.queue_entry_id = None;
                bug.retries = 0;
                if bug.queue_retries < 1 {
                    bug.queue_retries += 1;
                    bug.input = Some(text);
                    Ok(Outcome::Advanced)
                } else {
                    self.not_merged(bug, repo, false, text).await
                }
            }
            QueueState::Failed | QueueState::Cancelled => {
                let text = format!("The merge queue ended {:?}: {}", e.state, e.detail);
                if bug.queue_retries < 1 {
                    // Back to the fix step once, with the queue's detail. No
                    // further CI retry of the fix follows.
                    bug.queue_retries += 1;
                    bug.retries = 1;
                    bug.input = Some(text);
                    bug.queue_entry_id = None;
                    bug.set_state(State::Red);
                    Ok(Outcome::Advanced)
                } else {
                    self.raise(bug, State::Red, "merge queue failed", text)
                        .await
                }
            }
            // SYS-62: the owner's note is the fix step's new input; no retry is used up.
            QueueState::SentBack => {
                bug.owner_note = Some(e.detail);
                bug.owner_new_tests = Vec::new();
                bug.owner_test_added = false;
                bug.input = None;
                bug.retries = 0;
                bug.queue_entry_id = None;
                bug.set_state(State::Red);
                Ok(Outcome::Advanced)
            }
            QueueState::Dropped => {
                bug.detail = DROPPED.into();
                bug.resume_state = None;
                bug.inbox_item_id = None;
                bug.set_state(State::Exception);
                Ok(Outcome::Stopped)
            }
        }
    }

    // exception: wait for the answer (SYS-8).
    async fn exception(&self, bug: &mut Bug, repo: &RepoRef) -> Result<Outcome> {
        if bug.dropped() {
            return Ok(Outcome::Stopped);
        }
        let item = bug.inbox_item_id.context("exception without inbox item")?;
        let Some(answer) = self.ports.inbox.answer_with_author(item).await? else {
            return Ok(Outcome::Waiting);
        };
        match answer.option.as_str() {
            RETRY => {
                // bureau42's retry can be undone: record the head it was judged on, before
                // the rerun moves the branch.
                if answer.author.unconfirmed {
                    sqlx::query(
                        "update auto_decisions set head = $2
                         where item_id = $1 and item_case = 'retry' and head is null",
                    )
                    .bind(item)
                    .bind(bug.green_sha.as_ref().or(bug.red_sha.as_ref()))
                    .execute(&self.pool)
                    .await?;
                }
                let resume = bug.resume_state.take().unwrap_or_else(|| "red".into());
                bug.input = Some(retry_input(std::mem::take(&mut bug.detail), &answer));
                bug.retries = 0;
                bug.queue_retries = 0;
                bug.inbox_item_id = None;
                bug.set_state(State::parse(&resume)?);
                Ok(Outcome::Advanced)
            }
            RERUN => {
                let Some(merge) = bug.merge_sha.clone() else {
                    return Ok(Outcome::Waiting);
                };
                self.ports.code.restart_ci(repo, &merge).await?;
                // The wait for the rerun starts now.
                self.ci_waits
                    .lock()
                    .unwrap()
                    .remove(&(bug.id, merge.clone()));
                bug.input = Some(format!("{RERUNNING}{}", bug.detail));
                // The note that closes the issue quotes the detail.
                bug.detail = "CI on main did not pass at first and was run again.".into();
                bug.resume_state = None;
                bug.inbox_item_id = None;
                bug.set_state(State::Queued);
                Ok(Outcome::Advanced)
            }
            DROP => {
                // A merged fix stays visible. `dropped: ...` still counts as dropped.
                bug.detail = match &bug.merge_sha {
                    None => DROPPED.into(),
                    Some(_) if bug.detail.starts_with("timed out") => {
                        "dropped: fix merged; dropped after CI on main did not finish".into()
                    }
                    Some(_) => "dropped: fix merged; dropped after a red main".into(),
                };
                bug.resume_state = None;
                Ok(Outcome::Stopped)
            }
            _ => Ok(Outcome::Waiting),
        }
    }
}
