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

use b42_agent::contract::check_adapter;
use b42_agent::{
    AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
    RunMode, SessionArg, StepRequest, UsageQuery,
};
use std::path::{Path, PathBuf};

/// Codex, billed per token, with a usage query that its capabilities do not tell of.
struct HiddenQuery;

impl AgentCli for HiddenQuery {
    fn id(&self) -> AgentId {
        CodexAgent.id()
    }
    fn capabilities(&self) -> Capabilities {
        CodexAgent.capabilities()
    }
    fn defaults(&self) -> (&'static str, &'static str) {
        CodexAgent.defaults()
    }
    fn api_hosts(&self) -> &'static [&'static str] {
        CodexAgent.api_hosts()
    }
    fn login_forms(&self, login: &str) -> Vec<String> {
        CodexAgent.login_forms(login)
    }
    fn launch(&self, req: &StepRequest, mode: RunMode) -> anyhow::Result<Launch> {
        CodexAgent.launch(req, mode)
    }
    fn credential(&self) -> CredentialSpec {
        CodexAgent.credential()
    }
    fn decoder(&self) -> Box<dyn EventDecoder> {
        CodexAgent.decoder()
    }
    fn transcript(&self, home: &Path, session: SessionArg<'_>) -> Option<PathBuf> {
        CodexAgent.transcript(home, session)
    }
    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }
    fn usage_query(&self) -> Option<UsageQuery> {
        Some(UsageQuery {
            command: vec!["codex".into(), "usage".into()],
            parse: |_| anyhow::bail!("no usage to read"),
        })
    }
    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        CodexAgent.permission_prompt(request)
    }
    fn render_line(&self, line: &str) -> Vec<String> {
        CodexAgent.render_line(line)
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
        &CodexAgent::plan(2, 5),
        &Fixtures {
            stream: "",
            usage: Usage::default(),
        },
    );
}
