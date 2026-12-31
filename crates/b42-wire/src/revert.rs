use crate::github::GitHub;
use anyhow::Result;
use b42_auto::undo::{MergedPull, Revert, Reverter};
use b42_bug::ports::RepoRef;
use sqlx::PgPool;

pub struct LiveReverter;

impl LiveReverter {
    pub fn new(_github: &GitHub, _repo: &RepoRef, _db: &PgPool) -> Self {
        todo!()
    }
}

impl Reverter for LiveReverter {
    async fn revert(&self, _decision: i64, _merged: &[MergedPull]) -> Result<Revert> {
        todo!()
    }
}
