mod common;
use b42_runner::UsageTracker;

/// Totals from the spike's `metrics.py` on the same lines (tests/fixtures/expected.json).
#[test]
fn sys15_usage_dedup_by_message_id() {
    let mut t = UsageTracker::new();
    for l in common::fixture_lines() {
        t.feed_line(&l);
    }
    let u = t.usage();
    assert_eq!(u.turns, 7);
    assert_eq!(u.input, 14);
    assert_eq!(u.cache_write, 22389);
    assert_eq!(u.cache_read, 151804);
    assert_eq!(u.output, 99);
    assert_eq!(u.total_tokens(), 14 + 22389 + 151804 + 99);
}

#[test]
fn sys15_plan_usage_matches_metrics_py() {
    let mut t = UsageTracker::new();
    for l in common::fixture_lines() {
        t.feed_line(&l);
    }
    // metrics.py rounds to 3 decimals: "pu": 0.106
    let pu = (t.usage().plan_usage * 1000.0).round() / 1000.0;
    assert_eq!(pu, 0.106);
}

#[test]
fn sys15_plan_usage_weights_by_model_and_cache_ttl() {
    let line = |model: &str| {
        format!(
            r#"{{"type":"assistant","message":{{"id":"m_{model}","model":"{model}","usage":{{"input_tokens":1000000,"output_tokens":1000000,"cache_read_input_tokens":1000000,"cache_creation_input_tokens":2000000,"cache_creation":{{"ephemeral_1h_input_tokens":1000000}}}}}}}}"#
        )
    };
    let mut t = UsageTracker::new();
    t.feed_line(&line("claude-opus-9"));
    // 4 + (1M 5m write x1.25 x4 = 5) + (1M 1h write x2 x4 = 8) + 0.2 + 20
    assert!((t.usage().plan_usage - 37.2).abs() < 1e-9);
    let mut t = UsageTracker::new();
    t.feed_line(&line("claude-haiku-9"));
    assert!((t.usage().plan_usage - 0.935).abs() < 1e-9);
    let mut t = UsageTracker::new();
    t.feed_line(&line("something-else")); // unknown model weighs as sonnet
    assert!((t.usage().plan_usage - 18.6).abs() < 1e-9);
}

#[test]
fn sys15_non_usage_lines_are_ignored() {
    let mut t = UsageTracker::new();
    t.feed_line("not json");
    t.feed_line(r#"{"type":"user","message":{"usage":{"input_tokens":5}}}"#);
    t.feed_line(r#"{"type":"assistant","message":{"id":"x","usage":{}}}"#);
    assert_eq!(t.usage().total_tokens(), 0);
}
