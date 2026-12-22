//! Usage from the stream-json transcript (SYS-15), a port of the spike's `metrics.py`.

use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub turns: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    /// All cache writes (5 minute and 1 hour).
    pub cache_write: u64,
    /// The 1 hour part of `cache_write`.
    pub cache_write_1h: u64,
    /// Plan usage with the ADR-0040 weights, unrounded.
    pub plan_usage: f64,
}

impl Usage {
    /// What the budget counts.
    pub fn total_tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
}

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

/// Feeds transcript lines in and keeps the running totals.
/// A message id counts once: Claude Code repeats an assistant message per content block.
#[derive(Debug, Default)]
pub struct UsageTracker {
    seen: HashSet<Option<String>>,
    usage: Usage,
}

impl UsageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    /// Feed one line; lines that are not JSON or carry no usage are ignored.
    pub fn feed_line(&mut self, line: &str) {
        let Ok(d) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if d.get("type").and_then(Value::as_str) != Some("assistant") {
            return;
        }
        let Some(m) = d.get("message") else { return };
        let Some(u) = m
            .get("usage")
            .filter(|u| u.as_object().is_some_and(|o| !o.is_empty()))
        else {
            return;
        };
        let id = m.get("id").and_then(Value::as_str).map(str::to_owned);
        if !self.seen.insert(id) {
            return;
        }
        let (wi, wo, wr) = weights(m.get("model").and_then(Value::as_str).unwrap_or(""));
        let input = num(u, "input_tokens");
        let output = num(u, "output_tokens");
        let read = num(u, "cache_read_input_tokens");
        let cw = num(u, "cache_creation_input_tokens");
        let cw1h = u
            .get("cache_creation")
            .map_or(0, |c| num(c, "ephemeral_1h_input_tokens"));
        let t = &mut self.usage;
        t.turns += 1;
        t.input += input;
        t.output += output;
        t.cache_read += read;
        t.cache_write += cw;
        t.cache_write_1h += cw1h;
        t.plan_usage += (input as f64 * wi
            + (cw as f64 - cw1h as f64) * wi * 1.25
            + cw1h as f64 * wi * 2.0
            + read as f64 * wr
            + output as f64 * wo)
            / 1e6;
    }
}
