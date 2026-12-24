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
    /// SYS-38: the plan window is at 85 % or more; no run starts, nothing is recorded.
    /// `ASSUMPTION`: the window size is a daemon setting (`B42_PLAN_WINDOW_PU`), not read
    /// from the plan.
    #[error("{}", usage_guard_text(*used_pu, *window_pu, frees_at.as_deref()))]
    UsageGuard {
        used_pu: f64,
        window_pu: f64,
        frees_at: Option<String>,
    },
}

fn usage_guard_text(used_pu: f64, window_pu: f64, frees_at: Option<&str>) -> String {
    format!(
        "waiting: plan window at {:.0} % ({used_pu:.2} of {window_pu:.2} pu), new runs wait from {:.0} %{}",
        used_pu / window_pu * 100.0,
        b42_store::usage::GUARD_SHARE * 100.0,
        frees_at.map_or(String::new(), |t| format!("; frees from {t}"))
    )
}
