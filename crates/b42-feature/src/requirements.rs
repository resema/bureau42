//! F149 (arc42 06 "The requirements pass", 08 "When a requirement is
//! fulfilled"): the copy of the requirements in Postgres and their status.

use anyhow::Result;
use b42_bug::ports::{CodeHost, RepoRef};
use sqlx::PgPool;

/// Whether a requirement is fulfilled. It is shown as `fulfilled`,
/// `k of n stories shipped`, `proposed` or `no story yet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Fulfilled,
    NotYet { shipped: usize, stories: usize },
    Proposed,
    NoStoryYet,
}

impl std::fmt::Display for Status {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// A story that builds a requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementStory {
    /// The issue number of its feature.
    pub feature: i32,
    /// Its number in the feature.
    pub n: i32,
    /// Its id in the plan, such as `csv-writer`.
    pub slug: String,
    pub state: String,
}

/// One requirement as the owner reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub title: String,
    pub text: String,
    /// The ids of the linked requirements, in number order.
    pub links: Vec<String>,
    /// By feature and number.
    pub stories: Vec<RequirementStory>,
    /// The issue number of the feature it is from.
    pub feature: Option<i32>,
    pub file: String,
    pub status: Status,
}

/// One pass over one repository.
pub async fn pass(_pool: &PgPool, _code: &dyn CodeHost, _repo: &RepoRef) -> Result<()> {
    todo!()
}

/// The requirement `id` of a repository; `None` when the copy has none.
pub async fn read(_pool: &PgPool, _repo_id: i64, _id: &str) -> Result<Option<Requirement>> {
    todo!()
}
