//! The restricted launch of the deciding run (ADR-0035 point 6): refused unless an adapter
//! has one.

use b42_agent::fake::FakeAgent;
use b42_agent::{AgentCli, StepRequest};

#[test]
fn an_adapter_without_a_restricted_command_refuses_the_launch() {
    let req = StepRequest {
        prompt: "decide".into(),
        model: "m".into(),
        effort: "medium".into(),
        session: None,
    };
    for agent in [FakeAgent::headless(), FakeAgent::interactive()] {
        assert!(agent.restricted_launch(&req).is_err());
    }
}
