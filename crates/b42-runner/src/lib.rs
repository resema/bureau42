//! Agent runner: one headless Claude Code run in a container per step (S3).

pub mod cli;
pub mod error;
pub mod fake;
pub mod follow;
pub mod lost;
pub mod permission;
pub mod rate_limits;
pub mod runner;
pub mod runtime;
pub mod session;
pub mod spec;
pub mod usage;
pub mod workspace;

pub use error::RunnerError;
pub use runner::{Commit, RunRequest, StepOutcome, run_step, run_step_with_window};
pub use runtime::{
    ContainerExit, ContainerRuntime, ContainerSpec, DockerCli, KeychainToken, RunMode,
    RunningContainer, Secret, TokenSource,
};
pub use spec::{Step, StepSpec};
pub use usage::{Usage, UsageTracker};
