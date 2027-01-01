//! `kimi -p --output-format stream-json` stdout (JSONL) as [`AgentEvent`]s.
//!
//! Shapes from a real run on this machine (kimi-code 2.11.1, 2026-12-31, fixture in
//! `tests/fixtures/`):
//!
//! - `{"role":"meta","type":"system.version","version":"2.11.1"}` first;
//! - `{"role":"assistant","content":"..."}` the reply, or
//!   `{"role":"assistant","tool_calls":[{"type":"function","id":"...","function":{"name":"Write","arguments":"..."}}]}`
//!   for a tool call;
//! - `{"role":"tool","tool_call_id":"...","content":"..."}` a tool result;
//! - `{"role":"meta","type":"session.resume_hint","session_id":"...","command":"...","content":"..."}`
//!   last: the id the CLI chose for its session.
//!
//! No line of a real run carried token usage: the CLI keeps usage in its internal session wire
//! log only, so no `AgentEvent::Usage` is emitted and a run's cost cannot be metered from the
//! stream (design `docs/design/kimi-cli-adapter.md` §"Token usage").
//! ASSUMPTION: a `-p` run is one turn — one `TurnEnded` per run, and a repeated line adds
//! nothing; if a future CLI version adds usage fields, map them here per message.
//! Anything else is ignored, as for the Codex decoder.

use b42_agent::{AgentEvent, EventDecoder};
use serde_json::Value;

/// The session id arrives once, in `session.resume_hint`; a repeated line adds nothing.
#[derive(Default)]
pub struct KimiDecoder {
    session_seen: bool,
    turn_ended: bool,
}

impl EventDecoder for KimiDecoder {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match (
            v.get("role").and_then(Value::as_str),
            v.get("type").and_then(Value::as_str),
        ) {
            (Some("meta"), Some("session.resume_hint")) if !self.session_seen => {
                self.session_seen = true;
                v.get("session_id")
                    .and_then(Value::as_str)
                    .map(|id| AgentEvent::Session(id.to_owned()))
                    .into_iter()
                    .collect()
            }
            (Some("assistant"), _) if !self.turn_ended => {
                if v.get("content")
                    .and_then(Value::as_str)
                    .is_some_and(|c| !c.is_empty())
                {
                    self.turn_ended = true;
                    vec![AgentEvent::TurnEnded]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_all(decoder: &mut KimiDecoder, lines: &str) -> Vec<AgentEvent> {
        lines.lines().flat_map(|l| decoder.feed(l)).collect()
    }

    const STREAM: &str = include_str!("../tests/fixtures/print-stream.jsonl");

    #[test]
    fn the_real_stream_decodes_to_one_turn_ended_and_the_session() {
        let mut d = KimiDecoder::default();
        let events = feed_all(&mut d, STREAM);
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(events[0], AgentEvent::TurnEnded);
        let AgentEvent::Session(id) = &events[1] else {
            panic!("no session: {events:?}");
        };
        assert!(id.starts_with("session_"), "{id}");
    }

    #[test]
    fn a_repeated_line_adds_nothing() {
        let mut d = KimiDecoder::default();
        let once = feed_all(&mut d, STREAM);
        let mut d = KimiDecoder::default();
        let twice = feed_all(&mut d, &format!("{STREAM}{STREAM}"));
        assert_eq!(once, twice);
    }

    #[test]
    fn unknown_lines_are_ignored() {
        let mut d = KimiDecoder::default();
        for junk in ["", "not json at all", "{}", "[1,2]", "\u{0}"] {
            assert!(d.feed(junk).is_empty(), "{junk:?}");
        }
        for line in [
            r#"{"role":"meta","type":"system.version","version":"2.11.1"}"#,
            r#"{"role":"tool","tool_call_id":"x","content":"y"}"#,
            r#"{"role":"assistant","tool_calls":[]}"#,
        ] {
            assert!(d.feed(line).is_empty(), "{line}");
        }
    }
}
