//! The second instance a deploy is rehearsed on (arc42 05, 07, 08, ADR-0058): it cannot act,
//! and nothing of it is left when it is removed.

use crate::target::Target;
use anyhow::Result;
use std::path::PathBuf;

/// One rehearsal of the deploy `id`, of the builds `old` and `new`.
pub struct Rehearsal {}

impl Rehearsal {
    /// `live` is the live instance; `herdr` the program to link; `added` the variables that
    /// follow the fixed environment list.
    pub fn new(
        live: Target,
        id: i64,
        old: &str,
        new: &str,
        herdr: PathBuf,
        added: Vec<(String, String)>,
    ) -> Rehearsal {
        todo!()
    }

    /// Make `<home>/rehearsal` and what it holds; returns its path.
    pub fn folder(&self) -> Result<PathBuf> {
        todo!()
    }

    /// The environment of every process of the rehearsal.
    pub fn environment(&self, database_url: &str) -> Vec<(String, String)> {
        todo!()
    }

    /// Step `database`: the folder and the container; returns the rehearsal's target.
    pub async fn database(&self) -> Result<Target> {
        todo!()
    }

    /// Step `dump`: the live database into the dump of `second`.
    pub async fn dump(&self, second: &Target) -> Result<()> {
        todo!()
    }

    /// Step `restore`: the dump into the database of `second`.
    pub async fn restore(&self, second: &Target) -> Result<()> {
        todo!()
    }

    /// Step `empty`: no rows but the migrations'.
    pub async fn empty(&self, second: &Target) -> Result<()> {
        todo!()
    }
}

/// An error when the home, herdr directory or database of `second` are the live ones.
pub fn check_apart(live: &Target, second: &Target) -> Result<()> {
    todo!()
}

/// Step `remove`: what is there of the rehearsal of the live instance's home.
pub async fn remove(live: &Target) -> Result<()> {
    todo!()
}
