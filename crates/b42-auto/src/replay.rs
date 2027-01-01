//! `b42 auto replay` (F179 story `replay`, SYS-177): the pass judges answered items, and
//! nothing is acted on.

use crate::decide::{Decider, GitHub, RunningBuild};
use anyhow::Result;
use b42_inbox::store::Item;
use sqlx::PgPool;
use std::future::Future;

/// Which answered items are replayed.
#[derive(Debug, Clone)]
pub struct Span {
    /// Answered at or after this time, as Postgres reads a `timestamptz`.
    pub since: String,
    /// Answered at or before this time; `None` is up to now.
    pub until: Option<String>,
    /// Only these items; empty is all of the span.
    pub items: Vec<i64>,
}

/// How a proposal compares with the recorded answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The same option; for a free-text answer the same meaning.
    Same,
    /// The item would stay open for the owner.
    Safer,
    Different,
}

/// One replayed item.
#[derive(Debug, Clone)]
pub struct Line {
    pub item: i64,
    /// The recorded option; of a free-text answer it also holds the text.
    pub recorded: String,
    /// What would be answered; `None` when the item would stay open.
    pub proposal: Option<String>,
    pub verdict: Verdict,
}

/// What a replay found.
#[derive(Debug, Clone)]
pub struct Report {
    /// The items that were run, or would stay open.
    pub lines: Vec<Line>,
    /// The `stuck` items that were counted and not run.
    pub stuck: usize,
}

impl Report {
    /// The number of items with this verdict.
    pub fn count(&self, _verdict: Verdict) -> usize {
        todo!()
    }

    /// The share of same or safer items among the lines, in percent.
    pub fn share(&self) -> f64 {
        todo!()
    }

    /// 1 when the bar or a critical item is missed, else 0.
    pub fn exit_code(&self, _bar: Option<u32>, _critical: &[i64]) -> i32 {
        todo!()
    }

    /// The report as printed.
    pub fn render(&self) -> String {
        todo!()
    }
}

/// Whether two free-text answers to an item mean the same.
pub trait Judge: Send + Sync {
    fn same_meaning(
        &self,
        item: &Item,
        recorded: &str,
        proposed: &str,
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// Put every item of `span` through the pass, and act on nothing.
pub async fn replay<A: Decider, G: GitHub, B: RunningBuild, J: Judge>(
    _db: &PgPool,
    _agent: &A,
    _github: &G,
    _build: &B,
    _judge: &J,
    _span: &Span,
) -> Result<Report> {
    todo!()
}
