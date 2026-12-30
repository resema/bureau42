//! What an open item is (F179 story `classify`).

use anyhow::Result;
use sqlx::PgPool;

/// What auto mode may answer (ADR-0035 point 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Intent,
    Cut,
    OpenQuestion,
    ProtectedPath,
    Deploy,
    Retry,
    Permission,
}

/// What an item is about, named by the ids of the record that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// `bugs.id`.
    Bug(i64),
    /// `features.id`.
    Feature(i64),
    /// A row of `stories`.
    Story { feature: i64, story: String },
    /// The Accept step of the feature with this `features.id`.
    Acceptance(i64),
    /// A row of `decision_items`.
    Question {
        repo: i64,
        pr: i32,
        path: String,
        q_id: String,
    },
    /// The commit a deploy offers.
    Deploy(String),
    /// `step_runs.id`.
    Run(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    pub case: Case,
    pub thing: Thing,
    /// The options the item offers, as stored.
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    Case(Classified),
    /// Left to the owner, and why.
    Waits(String),
}

/// What the item with this id is, from the record that holds it, never from its title or body.
pub async fn classify(db: &PgPool, item: i64) -> Result<Class> {
    todo!()
}
