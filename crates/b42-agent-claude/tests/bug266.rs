//! Bug #266: right after the plan's 5 hour window resets, `claude /usage` says
//! `Current session: 0% used` with no reset time, and its week line names the year.
use b42_agent_claude::plan_usage::parse;

/// The text captured on 2026-12-30 at 00:31 UTC, right after a reset (its first lines).
const AFTER_RESET: &str = "You are currently using your subscription to power your Claude Code usage\n\n\
     Current session: 0% used\n\
     Current week (all models): 20% used · day 1 of 7 · resets Jan 5, 2027 at 2pm (Europe/Zurich)\n\n\
     What's contributing to your usage?\n";

fn out(result: &str) -> String {
    serde_json::json!({"is_error": false, "result": result}).to_string()
}

#[test]
fn bug266_a_bare_zero_session_line_is_an_unused_window() {
    let u = parse(&out(AFTER_RESET)).expect("0% used with no reset time is an unused window");
    assert_eq!(u.five_hour.pct, 0.0);
}

#[test]
fn bug266_a_week_line_with_a_year_is_read() {
    let u = parse(&out(AFTER_RESET)).unwrap();
    let week = u.seven_day.expect("the week line names the year");
    assert_eq!(week.pct, 20.0);
    assert_eq!(
        (week.resets.month, week.resets.day, week.resets.hour),
        (1, 5, 14)
    );
}

#[test]
fn bug266_a_bare_session_line_above_zero_stays_an_error() {
    let text = AFTER_RESET.replace("Current session: 0% used", "Current session: 10% used");
    assert!(parse(&out(&text)).is_err());
}
