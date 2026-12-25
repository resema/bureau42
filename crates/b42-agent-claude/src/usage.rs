//! Usage from the stream-json transcript (SYS-15), a port of the spike's `metrics.py`.

use b42_agent::Usage;
use serde_json::Value;
use std::collections::HashSet;

/// ADR-0040 list-price weights in USD per Mtok: input, output, cache read.
/// Cache write is input x1.25 (5 min) or x2 (1 h). First match wins, default sonnet.
fn weights(model: &str) -> (f64, f64, f64) {
    const WEIGHTS: [(&str, (f64, f64, f64)); 3] = [
        ("opus", (4.0, 20.0, 0.2)),
        ("sonnet", (2.0, 10.0, 0.1)),
        ("haiku", (0.1, 0.5, 0.01)),
    ];
    WEIGHTS
        .iter()
        .find(|(k, _)| model.contains(k))
        .map_or((2.0, 10.0, 0.1), |(_, w)| *w)
}

fn num(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Keeps the message ids seen. A message id counts once: Claude Code repeats an assistant
/// message per content block.
#[derive(Debug, Default)]
pub struct UsageDedup {
    seen: HashSet<Option<String>>,
}

impl UsageDedup {
    /// The usage of one parsed line; `None` for lines that are not assistant messages, carry no
    /// usage, or repeat a message already counted.
    pub fn delta(&mut self, d: &Value) -> Option<Usage> {
        if d.get("type").and_then(Value::as_str) != Some("assistant") {
            return None;
        }
        let m = d.get("message")?;
        let u = m
            .get("usage")
            .filter(|u| u.as_object().is_some_and(|o| !o.is_empty()))?;
        let id = m.get("id").and_then(Value::as_str).map(str::to_owned);
        if !self.seen.insert(id) {
            return None;
        }
        let (wi, wo, wr) = weights(m.get("model").and_then(Value::as_str).unwrap_or(""));
        let input = num(u, "input_tokens");
        let output = num(u, "output_tokens");
        let read = num(u, "cache_read_input_tokens");
        let cw = num(u, "cache_creation_input_tokens");
        let cw1h = u
            .get("cache_creation")
            .map_or(0, |c| num(c, "ephemeral_1h_input_tokens"));
        Some(Usage {
            turns: 1,
            input,
            output,
            cache_read: read,
            cache_write: cw,
            cache_write_1h: cw1h,
            plan_usage: (input as f64 * wi
                + (cw as f64 - cw1h as f64) * wi * 1.25
                + cw1h as f64 * wi * 2.0
                + read as f64 * wr
                + output as f64 * wo)
                / 1e6,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::weights;

    #[test]
    fn a_5_6_model_id_gets_its_tier_price() {
        assert_eq!(weights("claude-sonnet-5-6"), (2.0, 10.0, 0.1));
        assert_eq!(weights("claude-opus-5-6"), (4.0, 20.0, 0.2));
    }
}
