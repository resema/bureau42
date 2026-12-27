//! Claude Code's usage limit message (#159). Claude Code writes it itself, as an `assistant`
//! line with the model `<synthetic>`; the agent's own answers carry a real model and tool
//! results are `user` lines, so a quote of the message does not count.
//!
//! `ASSUMPTION`: only the 5 hour message was seen (`You've hit your 5-hour limit · resets 10pm
//! (UTC)`, then `Usage limit reached · set to continue automatically at 10pm`); the form of the
//! weekly limit is not confirmed.

use b42_agent::ResetClock;
use serde_json::Value;

/// `Some` when the line says the limit is hit; inside, the reset time if it can be read.
pub fn usage_limit(line: &Value) -> Option<Option<ResetClock>> {
    if line["type"].as_str() != Some("assistant")
        || line["message"]["model"].as_str() != Some("<synthetic>")
    {
        return None;
    }
    line["message"]["content"]
        .as_array()?
        .iter()
        .filter_map(|b| b["text"].as_str())
        .find(|t| {
            (t.starts_with("You've hit your") && t.contains(" limit"))
                || t.starts_with("Usage limit reached")
        })
        .map(reset_clock)
}

/// `... resets 10pm (UTC)` or `... resets 10:30am (Europe/Berlin)`.
fn reset_clock(text: &str) -> Option<ResetClock> {
    let (_, rest) = text.split_once("resets ")?;
    let (clock, rest) = rest.split_once(" (")?;
    let (zone, _) = rest.split_once(')')?;
    let (clock, pm) = match clock.strip_suffix("am") {
        Some(c) => (c, false),
        None => (clock.strip_suffix("pm")?, true),
    };
    let (hour, minute) = clock.split_once(':').unwrap_or((clock, "0"));
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    ((1..=12).contains(&hour) && minute < 60).then(|| ResetClock {
        hour: hour % 12 + if pm { 12 } else { 0 },
        minute,
        zone: zone.to_owned(),
        window_hours: text.contains("5-hour").then_some(5),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(model: &str, text: &str) -> Value {
        json!({"type": "assistant", "message": {"model": model,
               "content": [{"type": "text", "text": text}]}})
    }

    const HIT: &str = "You've hit your 5-hour limit · resets 10pm (UTC)";

    #[test]
    fn bug159_the_reset_time_is_read() {
        let clock = usage_limit(&line("<synthetic>", HIT)).unwrap().unwrap();
        assert_eq!((clock.hour, clock.minute), (22, 0));
        assert_eq!(clock.zone, "UTC");
        assert_eq!(clock.window_hours, Some(5));
        let at = |t: &str| reset_clock(t).map(|c| (c.hour, c.minute));
        assert_eq!(at("resets 12am (UTC)"), Some((0, 0)));
        assert_eq!(at("resets 12:30pm (UTC)"), Some((12, 30)));
        assert_eq!(at("resets Dec 28, 3pm (UTC)"), None);
        assert_eq!(at("resets soon"), None);
    }

    #[test]
    fn bug159_a_quote_of_the_message_is_not_a_limit() {
        assert_eq!(usage_limit(&line("claude-sonnet-5-6", HIT)), None);
        let result = json!({"type": "user", "message": {"content":
            [{"type": "tool_result", "content": HIT}]}});
        assert_eq!(usage_limit(&result), None);
        assert_eq!(usage_limit(&line("<synthetic>", "API Error: 500")), None);
    }
}
