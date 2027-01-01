//! `codex exec --json` stdout (JSONL) as [`AgentEvent`]s.
//!
//! Event types and fields from the public docs, <https://learn.chatgpt.com/docs/non-interactive-mode>
//! (checked 2026-12-24): `thread.started` (`thread_id`), `turn.started`, `item.started` /
//! `item.completed` (`item` with `id`, `type`), `turn.completed` (`usage`: `input_tokens`,
//! `cached_input_tokens`, `output_tokens`, `reasoning_output_tokens`), `turn.failed`, `error`.
//!
//! ASSUMPTION: `turn.completed.usage` is per turn, not cumulative over the thread, so each
//! counts once and is a delta.
//! ASSUMPTION: `input_tokens` includes `cached_input_tokens` (OpenAI's convention), so the
//! uncached input is the difference; `reasoning_output_tokens` is part of `output_tokens`.
//! JSONL reports tokens, without a plan share.
//!
//! Anything else is ignored (design §8: unknown events are `Other`, and there is no such
//! variant until a consumer needs one).

use b42_agent::{AgentEvent, EventDecoder, Failure, Usage};
use serde_json::Value;
use std::path::Path;

/// The most characters of a `turn.failed` message that are kept.
const MAX_MESSAGE: usize = 2000;

/// `turn.completed` has no id, so a usage counts when a turn is open: `turn.started` opens it,
/// the first `turn.completed` after it counts and closes it. A repeated line adds nothing.
/// ASSUMPTION: every turn of a real run starts with `turn.started` (as in the docs' example).
#[derive(Default)]
pub struct CodexDecoder {
    turn_open: bool,
    plan: bool,
    thread_id: Option<String>,
    failure: Option<Failure>,
}

impl CodexDecoder {
    pub fn new(plan: bool) -> Self {
        Self {
            plan,
            ..Self::default()
        }
    }
}

/// The TPM limit of the API, which frees within a minute (#403). A request that is too large
/// for the limit by itself names it too, but says no `Rate limit reached`: waiting would not
/// help it.
fn tokens_per_minute(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    message.contains("rate limit reached") && message.contains("tokens per min")
}

fn num(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

impl EventDecoder for CodexDecoder {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        let kind = v.get("type").and_then(Value::as_str);
        // Only `turn.failed` ends the run: an `error` line may be one Codex retries after.
        if kind == Some("turn.failed")
            && let Some(message) = v["error"]["message"].as_str()
        {
            self.failure = Some(Failure {
                message: message.chars().take(MAX_MESSAGE).collect(),
                rate_limited: tokens_per_minute(message),
            });
        }
        match kind {
            Some("thread.started") => {
                self.thread_id = v
                    .get("thread_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                return self
                    .thread_id
                    .clone()
                    .map(AgentEvent::Session)
                    .into_iter()
                    .collect();
            }
            Some("turn.failed" | "error") if self.plan => {
                let error = v.get("error").unwrap_or(&v);
                let message = error["message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if error["code"] == "usage_limit_reached"
                    || message.contains("usage limit")
                    || message.contains("usage_limit_reached")
                {
                    return vec![AgentEvent::UsageLimit(None)];
                }
                return vec![];
            }
            Some("turn.started") => self.turn_open = true,
            Some("turn.completed") if self.turn_open => self.turn_open = false,
            _ => return vec![],
        }
        let Some(u) = v.get("usage").filter(|u| u.is_object()) else {
            return vec![];
        };
        let cached = num(u, "cached_input_tokens");
        vec![AgentEvent::Usage(Usage {
            turns: 1,
            input: num(u, "input_tokens").saturating_sub(cached),
            output: num(u, "output_tokens"),
            cache_read: cached,
            cache_write: 0,
            cache_write_1h: 0,
            plan_usage: 0.0,
        })]
    }

    fn failure(&self) -> Option<Failure> {
        self.failure.clone()
    }

    fn session_usage(&self, home: &Path) -> Option<Usage> {
        crate::session::usage(home, self.thread_id.as_deref()?)
    }
}
