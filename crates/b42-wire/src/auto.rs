//! The live ports of the pass of auto mode (F179 story `decide-run`).

use anyhow::Result;
use b42_agent::AgentCli;
use b42_agents::Registry;
use b42_auto::classify::Thing;
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild};
use b42_runner::runtime::{ContainerRuntime, DockerCli, Keychain, TokenSource};
use sqlx::PgPool;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The deciding run of one item: restricted, in a clone of the default branch.
pub struct DecidingRun<R, T> {
    pub pool: PgPool,
    pub runtime: R,
    pub tokens: T,
    pub agent: Arc<dyn AgentCli>,
    pub image: String,
    pub runs_dir: PathBuf,
    /// Clone URL is `<git_base>/<owner/name>.git`.
    pub git_base: String,
    pub timeout: Duration,
    /// bureau42's own repository, `owner/name`.
    pub self_repo: Option<String>,
}

impl DecidingRun<DockerCli, Keychain> {
    /// Docker and the Keychain item of the agent of the step `decide`.
    pub fn from_env(_pool: PgPool, _agents: &Registry) -> Result<Self> {
        todo!()
    }
}

impl<R, T> Decider for DecidingRun<R, T>
where
    R: ContainerRuntime + Send + Sync,
    T: TokenSource + Send + Sync,
{
    async fn decide(&self, _request: &Request) -> Result<Outcome> {
        todo!()
    }
}

/// GitHub's files and diffs, read for the pass.
pub struct LiveGitHub {
    pub pool: PgPool,
    pub gh: crate::gh::Gh,
    /// bureau42's own repository, `owner/name`.
    pub self_repo: Option<String>,
}

impl GitHub for LiveGitHub {
    async fn pull(&self, _item: i64, _thing: &Thing) -> Result<Pull> {
        todo!()
    }

    async fn head(&self, _item: i64, _thing: &Thing) -> Result<String> {
        todo!()
    }

    async fn compare(&self, _base: &str, _head: &str) -> Result<Diff> {
        todo!()
    }
}

/// One pass of auto mode with the live ports.
pub async fn pass<R, T, B>(_run: &DecidingRun<R, T>, _github: &LiveGitHub, _build: &B) -> Result<()>
where
    DecidingRun<R, T>: Decider,
    B: RunningBuild,
{
    todo!()
}
