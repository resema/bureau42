//! Read one issue: its text, author, state and changes (#209, SYS-153,
//! SYS-154). It reads one answer of GitHub and writes nothing.

use crate::Gh;
use anyhow::Result;

/// What a change changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Title,
    Body,
}

/// One change of the title or the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub part: Part,
    /// As GitHub gives it: `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    /// The login; `None` when GitHub does not name who changed it.
    pub editor: Option<String>,
}

/// One issue or pull request, as one answer of GitHub shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub title: String,
    /// Raw, as GitHub stores it.
    pub body: String,
    /// The login; `None` when GitHub names no author.
    pub author: Option<String>,
    pub open: bool,
    pub pull_request: bool,
    /// As GitHub gives it: `YYYY-MM-DDTHH:MM:SSZ`.
    pub created_at: String,
    pub labels: Vec<String>,
    /// Body edits and title renames.
    pub changes: Vec<Change>,
    /// `false` when there are more changes than were read.
    pub complete: bool,
}

/// Read issue `number` of `repo` (`owner/name`).
pub async fn read(gh: &Gh, repo: &str, number: i32) -> Result<Issue> {
    todo!()
}
