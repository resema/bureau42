//! The shared adapter contract (`b42_agent::contract`) against the Kimi fixture, recorded from a
//! real run (see `tests/fixtures/README.md`). The totals are zero: no line of a real run carries
//! token usage, so the decoder emits no `Usage`.

use b42_agent::Usage;
use b42_agent::contract::{Fixtures, assert_adapter};
use b42_agent_kimi::KimiAgent;

#[test]
fn kimi_meets_the_adapter_contract() {
    assert_adapter(
        &KimiAgent,
        &Fixtures {
            stream: include_str!("fixtures/print-stream.jsonl"),
            usage: Usage::default(),
        },
    );
}

use b42_agent::contract::check_adapter;
use b42_agent::{
    AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
    RunMode, SessionArg, StepRequest, UsageQuery,
};
use std::path::{Path, PathBuf};

/// Kimi, billed per token, with a usage query that its capabilities do not tell of.
struct HiddenQuery;

impl AgentCli for HiddenQuery {
    fn id(&self) -> AgentId {
        KimiAgent.id()
    }
    fn capabilities(&self) -> Capabilities {
        KimiAgent.capabilities()
    }
    fn defaults(&self) -> (&'static str, &'static str) {
        KimiAgent.defaults()
    }
    fn api_hosts(&self) -> &'static [&'static str] {
        KimiAgent.api_hosts()
    }
    fn login_forms(&self, login: &str) -> Vec<String> {
        KimiAgent.login_forms(login)
    }
    fn launch(&self, req: &StepRequest, mode: RunMode) -> anyhow::Result<Launch> {
        KimiAgent.launch(req, mode)
    }
    fn credential(&self) -> CredentialSpec {
        KimiAgent.credential()
    }
    fn decoder(&self) -> Box<dyn EventDecoder> {
        KimiAgent.decoder()
    }
    fn transcript(&self, home: &Path, session: SessionArg<'_>) -> Option<PathBuf> {
        KimiAgent.transcript(home, session)
    }
    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }
    fn usage_query(&self) -> Option<UsageQuery> {
        Some(UsageQuery {
            command: vec!["kimi".into(), "usage".into()],
            parse: |_| anyhow::bail!("no usage to read"),
        })
    }
    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        KimiAgent.permission_prompt(request)
    }
    fn render_line(&self, line: &str) -> Vec<String> {
        KimiAgent.render_line(line)
    }
}

#[test]
fn a_billed_adapter_with_an_undeclared_usage_query_is_reported() {
    let v = check_adapter(
        &HiddenQuery,
        &Fixtures {
            stream: "",
            usage: Usage::default(),
        },
    )
    .expect_err("the wrong adapter passed")
    .join("\n");
    assert!(v.contains("usage_query"), "{v}");
}

#[test]
fn plan_meets_the_same_contract() {
    assert_adapter(
        &KimiAgent::plan(2, 5),
        &Fixtures {
            stream: "",
            usage: Usage::default(),
        },
    );
}
