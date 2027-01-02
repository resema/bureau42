//! Errors the runner reports on purpose.

use b42_store::usage::{CLAUDE, LimitHold, Source, WeekHold};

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
    /// SYS-171: the owner paused bureau42; no run starts, nothing is recorded. The text is
    /// `b42_store::pause::Pause::text`.
    #[error("{0}")]
    Paused(String),
    /// F188: a bug put first holds every other run; no run starts, nothing is recorded.
    #[error("waiting: bug #{issue} of {repo} is put first")]
    BugFirst { repo: String, issue: i32 },
    /// #159: a run of this agent hit its usage limit; none of its runs starts until the hold
    /// ends.
    #[error("waiting: {0}")]
    UsageLimit(LimitHold),
    /// SYS-120: the budget of a CLI billed per token has no room, or its price is missing; no
    /// run starts, nothing is recorded. The text is the budget's reason.
    #[error("{0}")]
    Budget(String),
    /// SYS-38: the 5 h or the seven day window of the agent is at its limit (85 % by default) or
    /// more, or its usage cannot be read; no run starts, nothing is recorded. The share is always
    /// the CLI's own figure.
    #[error("{}", match week {
        Some(week) => week_text(agent, week, *limit),
        None => usage_guard_text(agent, *share, *basis, unread.as_deref(), *reserved, *limit, frees_at.as_deref()),
    })]
    UsageGuard {
        /// The id of the agent whose window it is.
        agent: String,
        /// See `PlanWindow::used_pu`.
        used_pu: f64,
        window_pu: f64,
        /// Used share of the window, 0.0 to 1.0 and above; not a number without a reading.
        share: f64,
        /// Why the usage cannot be read, when a try failed.
        unread: Option<String>,
        basis: Source,
        /// Share expected of the runs in flight and of the refused one (0: none in flight).
        reserved: f64,
        /// Share from which on new runs wait.
        limit: f64,
        frees_at: Option<String>,
        /// Set when the seven day window is at the limit (#233).
        week: Option<WeekHold>,
    },
}

/// `agent's `, to name another agent than Claude before "plan"; Claude's texts stay as they were.
fn of(agent: &str) -> String {
    if agent == CLAUDE {
        String::new()
    } else {
        format!("{agent}'s ")
    }
}

fn week_text(agent: &str, week: &WeekHold, limit: f64) -> String {
    let whose = if agent == CLAUDE {
        String::new()
    } else {
        format!("{agent}: ")
    };
    format!(
        "waiting: {whose}{week}, new runs wait from {:.0} %; frees from {}",
        limit * 100.0,
        week.frees_at
    )
}

fn usage_guard_text(
    agent: &str,
    share: f64,
    source: Source,
    unread: Option<&str>,
    reserved: f64,
    limit: f64,
    frees_at: Option<&str>,
) -> String {
    if source == Source::Unread {
        return format!(
            "waiting: {} plan usage cannot be read ({}), no new run starts",
            if agent == CLAUDE {
                "the".to_owned()
            } else {
                format!("{agent}'s")
            },
            unread.unwrap_or("no current reading")
        );
    }
    let expected = if reserved > 0.0 {
        format!(
            " plus {:.0} % expected of the runs in flight and this one",
            reserved * 100.0
        )
    } else {
        String::new()
    };
    format!(
        "waiting: {}plan window at {:.0} % ({}){expected}, new runs wait from {:.0} %{}",
        of(agent),
        share * 100.0,
        if agent == CLAUDE {
            source.label()
        } else {
            agent
        },
        limit * 100.0,
        frees_at.map_or(String::new(), |t| format!("; frees from {t}"))
    )
}
