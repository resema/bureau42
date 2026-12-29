//! Bug #208: right after the plan's 5 hour window resets, `claude /usage` has no current
//! session line, and the reading is taken as unreadable.
use b42_agent_claude::plan_usage::parse;

/// `ASSUMPTION`: the text right after a reset. It was not captured; it is the known form
/// without the session line.
#[test]
fn bug208_a_usage_text_with_no_session_line_is_an_unused_window() {
    let result = "You are currently using your subscription to power your Claude Code usage\n\n\
                  Current week (all models): 28% used · day 5 of 7 · resets Dec 29 at 12:30am (Europe/Zurich)\n";
    let out = serde_json::json!({"is_error": false, "result": result}).to_string();
    let u = parse(&out).expect("no session line means nothing of the window is used");
    assert_eq!(u.five_hour.pct, 0.0);
    assert_eq!(u.seven_day.map(|w| w.pct), Some(28.0));
}
