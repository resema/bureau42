//! Merge queue (SYS-6): serial per repository, on GitHub pull requests.

pub mod cmd;
pub mod engine;
pub mod fake;
pub mod forge;
pub mod gh;
mod migrations;
mod protect;

pub use cmd::{ExitError, QueueCmd, RepoCmd, run_all};
pub use engine::{RunOpts, RunReport, run_holds, run_repo};
pub use forge::{
    ChangedFile, CheckStatus, CommitResult, Diff, FileChange, MergeResult, PrInfo, PrState,
    QueueForge, Tree, UpdateResult,
};
pub use gh::GhCli;
