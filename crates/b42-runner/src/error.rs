//! Errors the runner reports on purpose.

/// A refusal or failure with a stable meaning for callers.
#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    /// SYS-9: a run with the same input exists; nothing was started.
    #[error("refused: step run {existing} already has the same input (bug {bug}, step {step})")]
    SameInput {
        existing: i64,
        bug: i64,
        step: String,
    },
}
