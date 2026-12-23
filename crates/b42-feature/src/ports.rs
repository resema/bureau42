//! What feature intake needs from the forge.

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::{Issue, RepoRef};

#[async_trait]
pub trait FeatureForge: Send + Sync {
    /// Open issues (not pull requests) labelled `feature`.
    async fn open_features(&self, repo: &RepoRef) -> Result<Vec<Issue>>;
}
