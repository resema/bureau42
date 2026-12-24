//! The shared adapter contract (`b42_agent::contract`) against Claude's recorded stream: the
//! run the usage tests of the runner were built from (`metrics.py` totals, with repeated
//! assistant messages).

use b42_agent::Usage;
use b42_agent::contract::{Fixtures, assert_adapter};
use b42_agent_claude::ClaudeAgent;

#[test]
fn claude_meets_the_adapter_contract() {
    assert_adapter(
        &ClaudeAgent,
        &Fixtures {
            stream: include_str!("../../b42-runner/tests/fixtures/spike_usage.stream.jsonl"),
            usage: Usage {
                turns: 7,
                input: 14,
                output: 99,
                cache_read: 151_804,
                cache_write: 22_389,
                cache_write_1h: 22_389,
                plan_usage: 0.0,
            },
        },
    );
}
