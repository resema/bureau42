//! Errors the runner reports on purpose.

use b42_store::usage::{LimitHold, Source};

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
    /// SYS-64: a deploy holds new steps; no run starts, nothing is recorded.
    #[error("waiting: the deploy of {sha} holds new steps")]
    Held { sha: String },
    /// #159: a run hit Claude's usage limit; no run starts until the hold ends.
    #[error("waiting: {0}")]
    UsageLimit(LimitHold),
    /// SYS-38: the plan window is at its limit (85 % by default) or more; no run starts, nothing is recorded.
    /// The share is Claude Code's own reading when a valid one exists, else the estimate
    /// (`ASSUMPTION`: the estimate's window size is a daemon setting, `B42_PLAN_WINDOW_PU`).
    #[error("{}", usage_guard_text(*used_pu, *window_pu, *share, *basis, *reserved, *limit, frees_at.as_deref()))]
    UsageGuard {
        used_pu: f64,
        window_pu: f64,
        /// Used share of the window, 0.0 to 1.0 and above, from `basis`.
        share: f64,
        basis: Source,
        /// Share expected of the runs in flight and of the refused one (0: none in flight).
        reserved: f64,
        /// Share from which on new runs wait.
        limit: f64,
        frees_at: Option<String>,
    },
}

fn usage_guard_text(
    used_pu: f64,
    window_pu: f64,
    share: f64,
    source: Source,
    reserved: f64,
    limit: f64,
    frees_at: Option<&str>,
) -> String {
    let basis = match source {
        Source::Claude => "claude".to_owned(),
        Source::Estimate => format!("estimate: {used_pu:.2} of {window_pu:.2} pu"),
    };
    let expected = if reserved > 0.0 {
        format!(
            " plus {:.0} % expected of the runs in flight and this one",
            reserved * 100.0
        )
    } else {
        String::new()
    };
    format!(
        "waiting: plan window at {:.0} % ({basis}){expected}, new runs wait from {:.0} %{}",
        share * 100.0,
        limit * 100.0,
        frees_at.map_or(String::new(), |t| format!("; frees from {t}"))
    )
}
