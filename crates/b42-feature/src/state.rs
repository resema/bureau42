//! The feature states and the one rule for moving between them.

use anyhow::Result;

/// The states of ADR-0008.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idea,
    Shaped,
    IntentOk,
    Designed,
    Cut,
    CutOk,
    Planned,
    Building,
    Built,
    Accepted,
    Exception,
    Dropped,
}

impl State {
    pub const ALL: [State; 12] = [
        State::Idea,
        State::Shaped,
        State::IntentOk,
        State::Designed,
        State::Cut,
        State::CutOk,
        State::Planned,
        State::Building,
        State::Built,
        State::Accepted,
        State::Exception,
        State::Dropped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            State::Idea => "idea",
            State::Shaped => "shaped",
            State::IntentOk => "intent-ok",
            State::Designed => "designed",
            State::Cut => "cut",
            State::CutOk => "cut-ok",
            State::Planned => "planned",
            State::Building => "building",
            State::Built => "built",
            State::Accepted => "accepted",
            State::Exception => "exception",
            State::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Result<State> {
        State::ALL
            .into_iter()
            .find(|x| x.as_str() == s)
            .ok_or_else(|| anyhow::anyhow!("unknown feature state {s:?}"))
    }

    /// The next state on the way to `accepted`; `None` from `accepted`,
    /// `exception` and `dropped`.
    pub fn next(self) -> Option<State> {
        Some(match self {
            State::Idea => State::Shaped,
            State::Shaped => State::IntentOk,
            State::IntentOk => State::Designed,
            State::Designed => State::Cut,
            State::Cut => State::CutOk,
            State::CutOk => State::Planned,
            State::Planned => State::Building,
            State::Building => State::Built,
            State::Built => State::Accepted,
            State::Accepted | State::Exception | State::Dropped => return None,
        })
    }

    /// `accepted` and `dropped` are final (G4 B1: `built` no longer is; it goes to `accepted` or `dropped`).
    pub fn is_final(self) -> bool {
        matches!(self, State::Accepted | State::Dropped)
    }
}

/// Whether a feature in `from` may move to `to`. `resume` is the state it
/// was in when the exception was raised (only read when `from` is
/// `exception`).
///
/// The rule:
/// - one step forward along `idea -> shaped -> intent-ok -> designed -> cut
///   -> cut-ok -> planned -> building -> built -> accepted`, never a skip;
/// - the two send-backs of SYS-20: T1 `shaped -> idea` (Shape runs again)
///   and T2 `cut -> designed` (Cut runs again), and the Check step's revise round
///   (ADR-0011, SYS-31) that adds `cut -> intent-ok` (Design runs again); no other step
///   back;
/// - from any state that is not final, to `exception` or `dropped`;
/// - from `exception`, back to `resume` or to `dropped`;
/// - `built` goes to `accepted` or `dropped`, not to `exception` (G4 Q3 A; owner, 2026-12-25);
/// - nothing leaves `accepted` or `dropped`.
///
/// An undo (ADR-0034) goes back to the state that asks without this rule, see
/// `FeatureLane::rewind` in `shape.rs`.
pub fn allowed(from: State, to: State, resume: Option<State>) -> bool {
    if from.is_final() {
        return false;
    }
    if from == State::Built {
        return matches!(to, State::Accepted | State::Dropped);
    }
    match (from, to) {
        (State::Exception, State::Dropped) => true,
        (State::Exception, State::Exception) => false,
        (State::Exception, to) => resume == Some(to),
        (_, State::Exception | State::Dropped) => true,
        // Send-backs at T1 and T2 (SYS-20, ADR-0006), and the Check step's one revise round
        // (ADR-0011): at T2 it may rerun Design too.
        // SYS-62: the owner sends the design pull request back from the merge queue.
        (State::CutOk, State::Designed) => true,
        (State::Shaped, State::Idea) | (State::Cut, State::Designed | State::IntentOk) => true,
        (from, to) => from.next() == Some(to),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use State::*;

    #[test]
    fn strings_round_trip() {
        for s in State::ALL {
            assert_eq!(State::parse(s.as_str()).unwrap(), s);
        }
        assert!(State::parse("shape").is_err());
    }

    #[test]
    fn sys16_forward_steps_are_allowed() {
        let path = [
            Idea, Shaped, IntentOk, Designed, Cut, CutOk, Planned, Building, Built,
        ];
        for w in path.windows(2) {
            assert!(allowed(w[0], w[1], None), "{:?} -> {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn sys16_skips_and_steps_back_are_forbidden() {
        assert!(!allowed(Idea, IntentOk, None));
        assert!(!allowed(Idea, Planned, None));
        assert!(!allowed(Planned, Built, None));
        assert!(!allowed(Designed, IntentOk, None));
        assert!(!allowed(CutOk, Cut, None));
        assert!(!allowed(Idea, Idea, None));
    }

    #[test]
    fn sys20_send_back_at_t1_and_t2_reruns_the_step() {
        assert!(allowed(Shaped, Idea, None));
        assert!(allowed(Cut, Designed, None));
        // ADR-0011: the Check step's revise round may rerun Design from `cut`.
        assert!(allowed(Cut, IntentOk, None));
    }

    #[test]
    fn sys16_any_open_state_goes_to_exception_or_dropped() {
        for s in [Idea, Shaped, IntentOk, Designed, Cut, CutOk] {
            assert!(allowed(s, Exception, None), "{s:?}");
            assert!(allowed(s, Dropped, None), "{s:?}");
        }
    }

    #[test]
    fn sys16_exception_returns_only_to_where_it_was_raised_or_drops() {
        assert!(allowed(Exception, Designed, Some(Designed)));
        assert!(!allowed(Exception, Cut, Some(Designed)));
        assert!(!allowed(Exception, Designed, None));
        assert!(allowed(Exception, Dropped, Some(Designed)));
        assert!(allowed(Exception, Dropped, None));
        assert!(!allowed(Exception, Exception, Some(Exception)));
    }

    #[test]
    fn sys48_built_goes_to_accepted_or_dropped_not_exception() {
        assert!(allowed(Built, Accepted, None));
        assert!(allowed(Built, Dropped, None));
        for to in State::ALL
            .into_iter()
            .filter(|s| !matches!(s, Accepted | Dropped))
        {
            assert!(!allowed(Built, to, Some(to)), "built -> {to:?}");
        }
        assert!(!allowed(Building, Accepted, None));
    }

    #[test]
    fn sys16_final_states_have_no_way_out() {
        for to in State::ALL {
            assert!(!allowed(Accepted, to, Some(to)), "accepted -> {to:?}");
            assert!(!allowed(Dropped, to, Some(to)), "dropped -> {to:?}");
        }
    }
}
