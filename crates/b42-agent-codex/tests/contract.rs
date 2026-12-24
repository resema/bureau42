//! The shared adapter contract (`b42_agent::contract`) against the Codex fixture.
//! ASSUMPTION: the fixture is not a recording (see `tests/fixtures/README.md`); the totals are
//! the two `turn.completed` lines (input minus cached, output, cached).

use b42_agent::Usage;
use b42_agent::contract::{Fixtures, assert_adapter};
use b42_agent_codex::CodexAgent;

#[test]
fn codex_meets_the_adapter_contract() {
    assert_adapter(
        &CodexAgent,
        &Fixtures {
            stream: include_str!("fixtures/exec-json.jsonl"),
            usage: Usage {
                turns: 2,
                input: 1315,
                output: 172,
                cache_read: 24_448,
                ..Usage::default()
            },
        },
    );
}
