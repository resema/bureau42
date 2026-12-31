//! The GitHub operations the queue needs.

use anyhow::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrState {
    Open,
    Closed,
    Merged { sha: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrInfo {
    pub state: PrState,
    pub head_sha: String,
    /// The head branch's name.
    pub head_ref: String,
    pub title: String,
    pub body: String,
    pub base: String,
    pub mergeable: Option<bool>,
    /// The head is in another repository (#183): the queue leaves it alone.
    pub fork: bool,
}

/// One file of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    /// The old path of a rename.
    pub previous: Option<String>,
    /// The blob at the head; `None` when the file is removed.
    pub blob: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub files: Vec<ChangedFile>,
    /// False when GitHub cut the list: there may be more files.
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateResult {
    /// Main was merged into the branch; this is the new head.
    Updated(String),
    /// The branch already contained main; this is the head.
    UpToDate(String),
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckStatus {
    Pending,
    Success,
    /// Names of the failing checks.
    Failure(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeResult {
    Merged(String),
    HeadChanged,
}

/// Failed checks of a commit whose jobs GitHub never started (#182).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotStarted {
    pub url: String,
    /// GitHub's words.
    pub reason: String,
}

/// Every file at one ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    /// Path to blob.
    pub files: std::collections::BTreeMap<String, String>,
    /// False when GitHub cut the list.
    pub complete: bool,
}

/// One change of a commit the queue makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileChange {
    /// The same content under another path.
    Rename {
        from: String,
        to: String,
        blob: String,
    },
    Write {
        path: String,
        content: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitResult {
    /// The new head.
    Committed(String),
    HeadChanged,
}

/// `repo` is `owner/name`.
#[allow(async_fn_in_trait)]
pub trait QueueForge {
    async fn pr(&self, repo: &str, pr: i32) -> Result<PrInfo>;
    /// Merge the base into the head, guarded by `info.head_sha`.
    async fn update_branch(&self, repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult>;
    /// `required` must each have succeeded on `sha` (SYS-63).
    async fn checks(&self, repo: &str, sha: &str, required: &[String]) -> Result<CheckStatus>;
    /// Whether `sha` has failed checks and each of them was cancelled (#329).
    async fn only_cancelled(&self, _repo: &str, _sha: &str) -> Result<bool> {
        Ok(false)
    }
    /// Whether the failed checks of `sha` are jobs that never started.
    async fn not_started(&self, _repo: &str, _sha: &str) -> Result<Option<NotStarted>> {
        Ok(None)
    }
    /// Ask for the failed CI runs of `sha` to run again.
    async fn restart_ci(&self, _repo: &str, _sha: &str) -> Result<()> {
        Ok(())
    }
    /// A file at `git_ref`; `None` when it is not there.
    async fn read_file(&self, repo: &str, git_ref: &str, path: &str) -> Result<Option<String>>;
    /// What `head` changes since it left `base`.
    async fn diff(&self, repo: &str, base: &str, head: &str) -> Result<Diff>;
    async fn close(&self, repo: &str, pr: i32) -> Result<()>;
    async fn tree(&self, repo: &str, git_ref: &str) -> Result<Tree>;
    async fn blob(&self, repo: &str, sha: &str) -> Result<Vec<u8>>;
    /// One commit on the branch of `pr`, only while that branch is at `info.head_sha`.
    /// Returns once the pull request shows the new head.
    async fn commit(
        &self,
        repo: &str,
        pr: i32,
        info: &PrInfo,
        message: &str,
        changes: &[FileChange],
    ) -> Result<CommitResult>;
    /// The queue waits for the owner: tell them. Silent by default.
    fn asked(&self, _subject: &str, _title: &str) {}
    /// Merge with a merge commit, guarded by the expected head sha.
    async fn merge(&self, repo: &str, pr: i32, sha: &str) -> Result<MergeResult>;
}
