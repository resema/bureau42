//! Bug #266: right after the plan's 5 hour window resets, `claude /usage` says
//! `Current session: 0% used` with no reset time, and the reading is taken as unreadable.
use b42_agent::ResetTime;
use b42_agent_claude::plan_usage::parse;

/// The two usage lines as the CLI printed them on 2026-12-30 00:30 UTC, just after a reset.
#[test]
fn bug266_a_bare_session_line_at_zero_is_an_unused_window() {
    let result = "Current session: 0% used\n\
                  Current week (all models): 20% used · day 1 of 7 · resets Jan 5, 2027 at 2pm (Europe/Zurich)\n";
    let out = serde_json::json!({"is_error": false, "result": result}).to_string();
    let u = parse(&out).expect("a bare 0 % session line means nothing of the window is used");
    assert_eq!(u.five_hour.pct, 0.0);
    assert_eq!(u.five_hour.resets, ResetTime::unnamed());
}
