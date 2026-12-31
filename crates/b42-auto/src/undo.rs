//! Carrying out an undo (F179 story `undo-core`).

use crate::classify::Thing;
use anyhow::Result;
use sqlx::PgPool;
use std::future::Future;

pub struct MergedPull {
    pub number: i32,
    pub sha: String,
}

pub enum Revert {
    Opened(i32),
    Conflict(String),
    AppliedMigration(String),
}

pub trait Reverter: Send + Sync {
    fn revert(
        &self,
        decision: i64,
        merged: &[MergedPull],
    ) -> impl Future<Output = Result<Revert>> + Send;
}

pub trait Containers: Send + Sync {
    fn remove(&self, container: &str) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Default)]
pub struct Work {
    pub queue_entry: Option<i64>,
    pub items: Vec<i64>,
    pub container: Option<String>,
    pub merged: Vec<MergedPull>,
}

pub async fn open(_db: &PgPool, _thing: &Thing) -> Result<Option<i64>> {
    todo!()
}

pub async fn carry(
    _db: &PgPool,
    _repo: i64,
    _decision: i64,
    _work: &Work,
    _containers: &impl Containers,
    _reverter: &impl Reverter,
) -> Result<()> {
    todo!()
}
