//! What feature intake needs from the forge.

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::Step;
use b42_bug::ports::{Issue, RepoRef};
use std::pin::Pin;

/// Why a run of a step would wait now, or nothing (#190, SYS-122).
///
/// The method has the form `#[async_trait]` expands to, so it is usable as `dyn StepGate` and
/// an `#[async_trait] impl` fits it.
pub trait StepGate: Send + Sync {
    /// `Some(reason)`: a run of `step` would wait for it. Records no run.
    fn waits<'life0, 'async_trait>(
        &'life0 self,
        step: Step,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait;
}

#[async_trait]
pub trait FeatureForge: Send + Sync {
    /// Open issues (not pull requests) labelled `feature`.
    async fn open_features(&self, repo: &RepoRef) -> Result<Vec<Issue>>;

    /// Whether the current title of issue `number` is the owner's (#183, #260).
    async fn title_by_owner(&self, _repo: &RepoRef, _number: i32) -> Result<bool> {
        Ok(true)
    }

    /// Tell the owner about a new Inbox item.
    async fn notify(&self, _title: &str, _body: &str) {}
}

/// The owner's answer to an Inbox item: one of its options and the note that
/// went with it (SYS-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub option: String,
    pub note: Option<String>,
}

/// The Inbox as the feature lane uses it: items of kind `intent` (T1) and
/// `exception`, answers with their note.
#[async_trait]
pub trait FeatureInbox: Send + Sync {
    /// Raise an item; returns its id.
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64>;
    /// The owner's answer, if given.
    async fn answer(&self, item: i64) -> Result<Option<Answer>>;
    /// Show the toast of an item that is already inserted (SYS-11).
    async fn toast(&self, _item: i64) -> Result<()> {
        Ok(())
    }
}

/// What the design pull request needs beyond the bug lane's `CodeHost`.
#[async_trait]
pub trait DesignHost: Send + Sync {
    /// Comment on the pull request, then close it without merging.
    async fn close_pr(&self, repo: &RepoRef, pr: i32, comment: &str) -> Result<()>;
    /// Delete the remote branch `branch` (a dropped story; best effort: absent is no error).
    async fn delete_branch(&self, repo: &RepoRef, branch: &str) -> Result<()>;
}
