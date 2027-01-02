//! Agent runner: one run of an agent CLI in a container per step. The CLI is an
//! `b42_agent::AgentCli` the caller passes; the runner knows no CLI.

pub mod cli;
pub mod deadline;
pub mod error;
pub mod fake;
pub mod follow;
pub mod lost;
pub mod permission;
pub mod plan_usage;
pub mod rate_limits;
pub mod runner;
pub mod runtime;
pub mod session;
pub mod spec;
pub mod trusted;
pub mod workspace;

pub use b42_agent::Usage;
pub use error::RunnerError;
pub use runner::{Commit, RunRequest, StepOutcome, run_step, run_step_past, run_step_with_window};
pub use runtime::{
    ContainerExit, ContainerRuntime, ContainerSpec, DockerCli, Keychain, RunMode, RunningContainer,
    Secret, TokenSource,
};
pub use spec::{Step, StepSpec};
