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
    pub base: String,
    pub mergeable: Option<bool>,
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

/// `repo` is `owner/name`.
#[allow(async_fn_in_trait)]
pub trait QueueForge {
    async fn pr(&self, repo: &str, pr: i32) -> Result<PrInfo>;
    /// Merge the base into the head, guarded by `info.head_sha`.
    async fn update_branch(&self, repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult>;
    async fn checks(&self, repo: &str, sha: &str) -> Result<CheckStatus>;
    /// Merge with a merge commit, guarded by the expected head sha.
    async fn merge(&self, repo: &str, pr: i32, sha: &str) -> Result<MergeResult>;
}
