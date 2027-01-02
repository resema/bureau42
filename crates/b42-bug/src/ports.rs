//! The ports the bug lane needs. Real adapters (GitHub, the merge queue, the
//! agent runner, the Inbox) are wired in G1.S4b; tests use `fakes`.

use anyhow::Result;
use async_trait::async_trait;
use b42_auto::undo::{MergedPull, Revert};
use b42_inbox::Answered;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A registered repository (a row of `repos`).
#[derive(Debug, Clone)]
pub struct RepoRef {
    pub id: i64,
    pub name: String,
    /// `owner/name` on GitHub.
    pub github: String,
    pub default_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub number: i32,
    pub title: String,
    pub body: String,
}

/// One failing test of a CI run, from the JUnit artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedTest {
    /// JUnit `classname`, for pytest the dotted module path
    /// (`tests.test_model`, `tests.test_model.TestX`).
    pub classname: String,
    /// JUnit `name`, parametrization suffix included (`test_x[1]`).
    pub name: String,
    pub message: String,
    pub details: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestOutcome {
    Passed,
    /// A `failure` or an `error`.
    Failed,
    Skipped,
}

/// One test case of a CI run's JUnit report, whatever its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    /// As in [`FailedTest`].
    pub classname: String,
    pub name: String,
    pub outcome: TestOutcome,
}

/// The JUnit report of a commit's CI runs, red ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// CI of the commit is not finished (or no run exists yet).
    Pending,
    /// Why there is no readable report.
    Missing(String),
    Cases(Vec<TestCase>),
    /// As [`CiStatus::NotStarted`].
    NotStarted {
        url: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiStatus {
    Pending,
    Success {
        url: String,
    },
    Failure {
        url: String,
        failed: Vec<FailedTest>,
        /// Tail of the CI log; may be empty, then the test messages stand in.
        log: String,
    },
    /// GitHub never started the failed jobs (#182): nothing was tested.
    NotStarted {
        url: String,
        /// GitHub's words.
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueState {
    Queued,
    Updating,
    Checking,
    Merged,
    Failed,
    Cancelled,
    /// The owner sent the pull request back over its protected paths (SYS-62); the entry's
    /// `detail` is their note.
    SentBack,
    /// The owner dropped it; the queue closed the pull request.
    Dropped,
}

/// The detail the merge queue gives when GitHub cannot update the branch (`b42-queue`,
/// engine.rs). ASSUMPTION: this text is the whole contract; the queue has no separate failure
/// code.
pub const QUEUE_CONFLICT: &str = "conflict with main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntryState {
    pub state: QueueState,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Reproduce,
    Fix,
    Shape,
    Design,
    Cut,
    Rebase,
    Check,
    /// A story's Test step (ADR-0012): tests only, CI must fail on exactly them.
    Test,
    /// A story's Build step (ADR-0012): code only, the Test step's tests stay as they are.
    Build,
    /// A story's Resolve step (ADR-0014): merges the default branch into the story branch.
    Resolve,
    /// A feature.s Accept step (ADR-0017): acceptance tests from the acceptance demo.
    Accept,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Reproduce => "reproduce",
            Step::Fix => "fix",
            Step::Shape => "shape",
            Step::Design => "design",
            Step::Cut => "cut",
            Step::Rebase => "rebase",
            Step::Check => "check",
            Step::Test => "test",
            Step::Build => "build",
            Step::Resolve => "resolve",
            Step::Accept => "accept",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StepRequest {
    pub repo: RepoRef,
    pub step: Step,
    /// The bug's id; for `Step::Shape`, `Step::Design`, `Step::Cut`, `Step::Rebase` and `Step::Check` the
    /// feature's id.
    pub bug_id: i64,
    /// For `Step::Test`, `Step::Build` and `Step::Resolve` the story id within the feature
    /// (`bug_id` is then the feature's id); `None` for every other step.
    pub story_id: Option<String>,
    pub prompt: String,
    /// Files (relative path, content) handed to the agent as its context.
    pub context_pack: Vec<(String, String)>,
    /// Branch to start from: the default branch to reproduce, `bug/<n>` to fix.
    pub base_branch: String,
    /// A branch of the repository whose head the runner makes available in the clone as
    /// `origin/<branch>`, with the history needed to merge it (the Rebase step). `None` for
    /// every other step.
    pub merge_branch: Option<String>,
    /// Where the step writes its handoff in the branch (SYS-32); `None` for a step that makes
    /// no commit (Check). The runner does not read it; the prompt names it and the lane checks it.
    pub handoff: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailReason {
    Budget,
    Timeout,
    AgentError,
    /// The runner refused: same input as an earlier failed run (SYS-9).
    SameInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepStatus {
    Succeeded,
    Failed { reason: FailReason, detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: String,
    pub message: String,
    /// Every path the commit touches (added, changed, deleted).
    pub files: Vec<String>,
    /// Added lines per file (without the leading `+`).
    pub added: BTreeMap<String, Vec<String>>,
    /// Removed lines per file (without the leading `-`), only for files that have any. A path the
    /// commit renames away has an entry with no lines; it is not in `files`.
    pub removed: BTreeMap<String, Vec<String>>,
    /// The parent shas; two or more for a merge commit. For a merge commit `files` and `added`
    /// are against its second parent (what the merge leaves different from the merged-in
    /// branch), not the combined diff.
    pub parents: Vec<String>,
}

/// A commit of a pull request branch as the description lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchCommit {
    /// The whole message: subject, blank line, body.
    pub message: String,
    pub merge: bool,
}

#[derive(Debug, Clone)]
pub struct StepResult {
    pub status: StepStatus,
    /// Local clone holding the commits.
    pub repo_dir: PathBuf,
    pub base_sha: String,
    /// Commits on top of `base_sha` along the first parent, oldest first.
    pub commits: Vec<CommitInfo>,
    /// The sha of `merge_branch` that was made available, when the request asked for one.
    pub merge_head: Option<String>,
}

/// Why an issue is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Completed,
    NotPlanned,
    Duplicate,
}

#[async_trait]
pub trait IssueForge: Send + Sync {
    /// How the issue was closed; `None` while it is open. A forge that cannot
    /// tell keeps the default, which says open.
    async fn closed_as(&self, _repo: &RepoRef, _issue: i32) -> Result<Option<Closed>> {
        Ok(None)
    }
    /// Open issues labelled `bug`.
    async fn open_bugs(&self, repo: &RepoRef) -> Result<Vec<Issue>>;
    /// The open `bug` issues intake accepts (ADR-0065), with the text it checked.
    async fn intake_bugs(&self, repo: &RepoRef) -> Result<Vec<Issue>>;
    /// Open an issue labelled `bug`; returns its number.
    async fn create_bug(&self, repo: &RepoRef, title: &str, body: &str) -> Result<i32>;
    async fn comment(&self, repo: &RepoRef, issue: i32, body: &str) -> Result<()>;
    /// Comment, then close.
    async fn close(&self, repo: &RepoRef, issue: i32, comment: &str) -> Result<()>;
    /// `close` that can be tried again: a forge that can read the comments does not post
    /// `comment` a second time when only the closing failed (#319).
    async fn close_once(&self, repo: &RepoRef, issue: i32, comment: &str) -> Result<()> {
        self.close(repo, issue, comment).await
    }
    /// Open a closed issue again; an open one stays open. A forge that cannot returns an
    /// error.
    async fn reopen(&self, _repo: &RepoRef, _issue: i32) -> Result<()> {
        anyhow::bail!("this forge cannot reopen an issue")
    }
    /// Whether the issue is closed. A forge that cannot tell says it is not.
    async fn issue_closed(&self, _repo: &RepoRef, _issue: i32) -> Result<bool> {
        Ok(false)
    }
}

#[async_trait]
pub trait CodeHost: Send + Sync {
    /// Content of `path` at `git_ref` on the remote, `None` when absent.
    async fn read_file(&self, repo: &RepoRef, git_ref: &str, path: &str) -> Result<Option<String>>;
    /// Names of the files directly inside `dir` at `git_ref`; empty when the
    /// directory is absent.
    async fn list_dir(&self, repo: &RepoRef, git_ref: &str, dir: &str) -> Result<Vec<String>>;
    /// Push `HEAD` of the local clone `dir` as remote branch `branch`;
    /// `force` replaces a branch that exists. Returns the pushed sha.
    async fn push_branch(
        &self,
        repo: &RepoRef,
        dir: &std::path::Path,
        branch: &str,
        force: bool,
    ) -> Result<String>;
    /// Paths the pull request changes against its base branch (all pages).
    async fn pr_files(&self, repo: &RepoRef, pr: i32) -> Result<Vec<String>>;
    /// The head commit of the pull request (what a check of the pull request is keyed by).
    async fn pr_head_sha(&self, repo: &RepoRef, pr: i32) -> Result<String>;
    /// The head commit of the default branch.
    async fn main_head(&self, repo: &RepoRef) -> Result<String>;
    /// CI of the commit `sha` (pull request or branch run).
    async fn ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus>;
    /// The test cases in the JUnit report of the successful CI runs of `sha`. The inner `Err`
    /// says why there is no readable report; the outer one is a call to try again later.
    async fn ci_tests(&self, repo: &RepoRef, sha: &str) -> Result<Result<Vec<TestCase>, String>>;
    /// Every test case of the finished CI runs of `sha`, green or red: what added tests are
    /// told apart by (SYS-3). The outer `Err` is a call to try again later.
    async fn test_report(&self, repo: &RepoRef, sha: &str) -> Result<Report>;
    /// The first parent of the commit `sha`.
    async fn parent_sha(&self, repo: &RepoRef, sha: &str) -> Result<String>;
    /// Open a pull request from `branch` into the default branch.
    async fn open_pr(&self, repo: &RepoRef, branch: &str, title: &str, body: &str) -> Result<i32>;
    /// Replace the description of the pull request (SYS-32: the brief is rebuilt after a step).
    async fn edit_pr_body(&self, repo: &RepoRef, pr: i32, body: &str) -> Result<()>;
    /// The open pull request from `branch` of this repository, if there is one. A host that
    /// cannot tell names none.
    async fn open_pr_of(&self, _repo: &RepoRef, _branch: &str) -> Result<Option<i32>> {
        Ok(None)
    }
    /// The commits of `branch` that the default branch lacks, oldest first, merge commits
    /// included and marked; none when the branch does not exist.
    async fn branch_commits(&self, repo: &RepoRef, branch: &str) -> Result<Vec<BranchCommit>>;
    /// The merge commit when the pull request is merged.
    async fn pr_merge_sha(&self, repo: &RepoRef, pr: i32) -> Result<Option<String>>;
    /// The files a merge of the default branch into `branch` leaves in conflict. A host that
    /// cannot tell names none.
    async fn conflict_files(&self, _repo: &RepoRef, _branch: &str) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    /// Commit `text` as the file `path` on `branch`, only if the file there is still `read`.
    /// A host that cannot returns an error.
    async fn commit_file(
        &self,
        _repo: &RepoRef,
        _branch: &str,
        _path: &str,
        _read: &str,
        _text: &str,
        _message: &str,
    ) -> Result<()> {
        anyhow::bail!("this code host cannot commit a file")
    }
    /// CI of the default branch at `sha`.
    async fn main_ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus>;
    /// Ask for the failed CI runs of `sha` to run again. A host that cannot does nothing.
    async fn restart_ci(&self, _repo: &RepoRef, _sha: &str) -> Result<()> {
        Ok(())
    }
}

/// SYS-38: the runner refused to start a run because the plan window is at its limit or
/// more, or its usage cannot be read.
/// A runner returns it as the `Err` of `StepRunner::run`. The lanes do not catch it: the tick
/// ends before the bug or feature is saved, so its state is unchanged (no failed run, rerun,
/// exception or Inbox item) and the next daemon pass tries again.
#[derive(Debug)]
pub struct PlanWindowHeld(pub String);

impl std::fmt::Display for PlanWindowHeld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlanWindowHeld {}

#[async_trait]
pub trait StepRunner: Send + Sync {
    async fn run(&self, req: &StepRequest) -> Result<StepResult>;
}

#[async_trait]
pub trait Queue: Send + Sync {
    /// Put a pull request into the merge queue; returns the entry id.
    async fn enqueue(&self, repo: &RepoRef, pr: i32, branch: &str) -> Result<i64>;
    async fn entry(&self, id: i64) -> Result<QueueEntryState>;
}

/// What the bug lane needs beyond its five ports to carry out an undo (ADR-0034).
#[async_trait]
pub trait Undo: Send + Sync {
    /// Open one pull request from `undo/<decision>` that reverts `merged`.
    async fn revert(&self, repo: &RepoRef, decision: i64, merged: &[MergedPull]) -> Result<Revert>;
    /// Force `branch` back to the commit `head`.
    async fn put_back(&self, repo: &RepoRef, branch: &str, head: &str) -> Result<()>;
    /// Apply the change of `head`, which was merged as `merge_sha`, on the fresh branch
    /// `branch` from the default branch, and push it. Returns the new head; the inner `Err`
    /// says why the change does not apply.
    async fn reapply(
        &self,
        repo: &RepoRef,
        head: &str,
        merge_sha: &str,
        branch: &str,
    ) -> Result<std::result::Result<String, String>>;
    async fn reopen_issue(&self, repo: &RepoRef, issue: i32) -> Result<()>;
    /// Remove the container of the step run with the id `run`.
    async fn remove_container(&self, run: &str) -> Result<()>;
}

/// An answer to an Inbox item: one of its options, the note that went with it and who gave
/// it (F179).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub option: String,
    pub note: Option<String>,
    pub author: Answered,
}

#[async_trait]
pub trait Inbox: Send + Sync {
    /// Raise an item of kind `exception`; returns its id.
    async fn raise_exception(
        &self,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64>;
    /// The owner's answer, if given.
    async fn answer(&self, item: i64) -> Result<Option<String>>;
    /// The answer with its note and author, if given. An Inbox that keeps neither says the
    /// owner answered without a note.
    async fn answer_with_author(&self, item: i64) -> Result<Option<Answer>> {
        Ok(self.answer(item).await?.map(|option| Answer {
            option,
            note: None,
            author: b42_inbox::answered("owner", None, None),
        }))
    }
    /// Show the toast of an item that is already inserted (SYS-11).
    async fn toast(&self, _item: i64) -> Result<()> {
        Ok(())
    }
}
