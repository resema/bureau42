//! One pass of auto mode (F179 story `pass`).

use crate::classify::{Classified, Thing};
use crate::rules::Changes;
use anyhow::Result;
use b42_inbox::store::Item;
use sqlx::PgPool;
use std::future::Future;

/// What the deciding run is given to judge.
#[derive(Debug, Clone)]
pub struct Request {
    pub item: Item,
    pub classified: Classified,
    /// `None` when the case has no diff.
    pub diff: Option<Diff>,
}

/// What a pull request, or a deploy, changes.
#[derive(Debug, Clone)]
pub struct Diff {
    /// What the rules judge.
    pub changes: Changes,
    /// The diff as text, as the run reads it.
    pub text: String,
    /// Every changed path with its blob at the head, `None` for a removed path (the old name
    /// of a rename too), as `b42_inbox::diff_fingerprint` takes them.
    pub blobs: Vec<(String, Option<String>)>,
}

/// The pull request an item is about.
#[derive(Debug, Clone)]
pub struct Pull {
    pub head: String,
    /// It is in bureau42's own repository.
    pub own_repository: bool,
    /// Against the default branch.
    pub diff: Diff,
}

/// How a deciding run ended. Any other failure is an `Err`.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// The content of `.b42/decide.json`, and the run in `step_runs`.
    Proposal { text: String, run: Option<i64> },
    /// The usage guard or the usage limit refused the run.
    Refused(String),
}

/// The deciding agent.
pub trait Decider: Send + Sync {
    fn decide(&self, request: &Request) -> impl Future<Output = Result<Outcome>> + Send;
}

/// GitHub's files and diffs.
pub trait GitHub: Send + Sync {
    /// The pull request that the item is about.
    fn pull(&self, item: i64, thing: &Thing) -> impl Future<Output = Result<Pull>> + Send;
    /// The head of that pull request now.
    fn head(&self, item: i64, thing: &Thing) -> impl Future<Output = Result<String>> + Send;
    /// What `head` changes since `base` in bureau42's own repository.
    fn compare(&self, base: &str, head: &str) -> impl Future<Output = Result<Diff>> + Send;
}

/// The build that runs now.
pub trait RunningBuild: Send + Sync {
    /// Its commit; `None` when it is not known.
    fn running(&self) -> Option<String>;
}

/// One pass of auto mode (arc42 06).
pub async fn pass<A: Decider, G: GitHub, B: RunningBuild>(
    _db: &PgPool,
    _agent: &A,
    _github: &G,
    _build: &B,
) -> Result<()> {
    todo!()
}
