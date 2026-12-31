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

use b42_agent::contract::check_adapter;
use b42_agent::{
    AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
    RunMode, SessionArg, StepRequest, UsageQuery,
};
use std::path::{Path, PathBuf};

#[test]
fn claude_declares_the_runners_model_and_effort_as_its_defaults() {
    assert_eq!(ClaudeAgent.defaults(), ("claude-sonnet-5-6", "medium"));
}

#[test]
fn claude_declares_its_api_host() {
    let hosts = ClaudeAgent.api_hosts();
    assert!(hosts.contains(&"api.anthropic.com"), "{hosts:?}");
    assert!(!hosts.contains(&"api.openai.com"), "{hosts:?}");
}

#[test]
fn claude_declares_no_empty_login_form() {
    // An empty form would be found in every file a push scan reads.
    let forms = ClaudeAgent.login_forms("dummy-login-value");
    assert!(forms.iter().all(|f| !f.is_empty()), "{forms:?}");
}

#[test]
fn claude_is_read_for_usage_and_not_billed_per_token() {
    let caps = format!("{:?}", ClaudeAgent.capabilities());
    assert!(caps.contains("usage_readings: true"), "{caps}");
    assert!(caps.contains("billed_per_token: false"), "{caps}");
    assert!(ClaudeAgent.usage_query().is_some());
}

/// Claude, but for the one thing a test changes.
struct Changed {
    /// Says it reads usage, and has no query to read it with.
    no_query: bool,
    /// No interactive mode, and so no prompts and no reading of a session; still queried.
    headless: bool,
}

impl AgentCli for Changed {
    fn id(&self) -> AgentId {
        ClaudeAgent.id()
    }
    fn capabilities(&self) -> Capabilities {
        let mut c = ClaudeAgent.capabilities();
        if self.headless {
            c.interactive = false;
            c.permission_prompts = false;
        }
        c
    }
    fn defaults(&self) -> (&'static str, &'static str) {
        ClaudeAgent.defaults()
    }
    fn api_hosts(&self) -> &'static [&'static str] {
        ClaudeAgent.api_hosts()
    }
    fn login_forms(&self, login: &str) -> Vec<String> {
        ClaudeAgent.login_forms(login)
    }
    fn launch(&self, req: &StepRequest, mode: RunMode) -> anyhow::Result<Launch> {
        if self.headless && mode == RunMode::Interactive {
            anyhow::bail!("no interactive mode");
        }
        ClaudeAgent.launch(req, mode)
    }
    fn credential(&self) -> CredentialSpec {
        ClaudeAgent.credential()
    }
    fn decoder(&self) -> Box<dyn EventDecoder> {
        ClaudeAgent.decoder()
    }
    fn transcript(&self, home: &Path, session: SessionArg<'_>) -> Option<PathBuf> {
        ClaudeAgent.transcript(home, session)
    }
    fn plan_reading_file(&self) -> Option<&'static str> {
        if self.headless {
            None
        } else {
            ClaudeAgent.plan_reading_file()
        }
    }
    fn usage_query(&self) -> Option<UsageQuery> {
        if self.no_query {
            None
        } else {
            ClaudeAgent.usage_query()
        }
    }
    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        ClaudeAgent.permission_prompt(request)
    }
    fn render_line(&self, line: &str) -> Vec<String> {
        ClaudeAgent.render_line(line)
    }
}

/// The contract over an empty stream: what is left is what the adapter declares.
fn declared(a: &dyn AgentCli) -> Result<(), Vec<String>> {
    check_adapter(
        a,
        &Fixtures {
            stream: "",
            usage: Usage::default(),
        },
    )
}

#[test]
fn an_adapter_that_says_it_has_usage_readings_without_a_usage_query_is_reported() {
    let v = declared(&Changed {
        no_query: true,
        headless: false,
    })
    .expect_err("the wrong adapter passed")
    .join("\n");
    assert!(v.contains("usage_query"), "{v}");
}

#[test]
fn a_headless_adapter_with_a_usage_query_has_usage_readings_and_passes() {
    let read = Changed {
        no_query: false,
        headless: true,
    };
    declared(&read).unwrap();
}
