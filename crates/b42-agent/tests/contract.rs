//! The contract suite against `FakeAgent`, and against deliberately wrong adapters: each must
//! be reported, and by the right check.

use anyhow::Result;
use b42_agent::contract::{Fixtures, check_adapter};
use b42_agent::fake::{FAKE_STREAM, FakeAgent};
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PermissionPrompt, RunMode, SessionArg, StepRequest, Usage, UsageQuery,
};
use std::path::{Path, PathBuf};

fn fixtures() -> Fixtures<'static> {
    Fixtures {
        stream: FAKE_STREAM,
        usage: Usage {
            turns: 2,
            input: 30,
            output: 12,
            ..Usage::default()
        },
    }
}

#[test]
fn fake_agent_passes_headless_and_interactive() {
    for agent in [FakeAgent::headless(), FakeAgent::interactive()] {
        check_adapter(&agent, &fixtures()).unwrap();

        // It declares all its facts: neither billed per token nor read.
        let caps = format!("{:?}", agent.capabilities());
        assert!(caps.contains("usage_readings: false"), "{caps}");
        assert!(caps.contains("billed_per_token: false"), "{caps}");
        assert!(agent.usage_query().is_none());
        let _defaults = agent.defaults();
        let _hosts = agent.api_hosts();
        let forms = agent.login_forms("dummy-login-value");
        assert!(forms.iter().all(|f| !f.is_empty()), "{forms:?}");
    }
}

/// A wrapper that changes one thing about the fake and passes the rest through.
struct Wrong {
    inner: FakeAgent,
    leak_on_argv: bool,
    lie_interactive: bool,
    escape_home: bool,
    double_count: bool,
    query_without_readings: bool,
    deny_prompts: bool,
}

impl Wrong {
    fn new() -> Self {
        Wrong {
            inner: FakeAgent::headless(),
            leak_on_argv: false,
            lie_interactive: false,
            escape_home: false,
            double_count: false,
            query_without_readings: false,
            deny_prompts: false,
        }
    }
}

struct DoubleCounting(Box<dyn EventDecoder>);

impl EventDecoder for DoubleCounting {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        // Forgets that a message may repeat: asks a fresh decoder every time.
        let _ = &self.0;
        let mut fresh = FakeAgent::headless().decoder();
        fresh.feed(line)
    }
}

impl AgentCli for Wrong {
    fn id(&self) -> AgentId {
        self.inner.id()
    }
    fn capabilities(&self) -> Capabilities {
        let mut c = self.inner.capabilities();
        c.interactive |= self.lie_interactive;
        c.permission_prompts &= !self.deny_prompts;
        c
    }
    fn defaults(&self) -> (&'static str, &'static str) {
        self.inner.defaults()
    }
    fn api_hosts(&self) -> &'static [&'static str] {
        self.inner.api_hosts()
    }
    fn login_forms(&self, login: &str) -> Vec<String> {
        self.inner.login_forms(login)
    }
    fn usage_query(&self) -> Option<UsageQuery> {
        if self.query_without_readings {
            Some(UsageQuery {
                command: vec!["fake-agent".into(), "usage".into()],
                parse: |_| anyhow::bail!("the fake has no usage to read"),
            })
        } else {
            self.inner.usage_query()
        }
    }
    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        // With `lie_interactive` the inner fake still refuses Interactive.
        let mut l = self.inner.launch(req, mode)?;
        if self.leak_on_argv {
            l.command.push(format!(
                "--token={}=sk-ant-oat01-abc",
                self.credential().env
            ));
        }
        if self.escape_home {
            l.dirs.push(PathBuf::from("../outside"));
        }
        Ok(l)
    }
    fn credential(&self) -> CredentialSpec {
        self.inner.credential()
    }
    fn decoder(&self) -> Box<dyn EventDecoder> {
        if self.double_count {
            Box::new(DoubleCounting(self.inner.decoder()))
        } else {
            self.inner.decoder()
        }
    }
    fn transcript(&self, home: &Path, s: SessionArg<'_>) -> Option<PathBuf> {
        self.inner.transcript(home, s)
    }
    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }
    fn permission_prompt(&self, r: &str) -> PermissionPrompt {
        self.inner.permission_prompt(r)
    }
    fn render_line(&self, l: &str) -> Vec<String> {
        self.inner.render_line(l)
    }
}

fn violations(w: &Wrong) -> String {
    check_adapter(w, &fixtures())
        .expect_err("the wrong adapter passed")
        .join("\n")
}

#[test]
fn a_token_on_the_argv_is_reported() {
    let v = violations(&Wrong {
        leak_on_argv: true,
        ..Wrong::new()
    });
    assert!(v.contains("holds the credential"), "{v}");
}

#[test]
fn double_counted_usage_is_reported() {
    let v = violations(&Wrong {
        double_count: true,
        ..Wrong::new()
    });
    assert!(
        v.contains("repeated line changes the usage") || v.contains("usage of the stream"),
        "{v}"
    );
}

#[test]
fn a_file_outside_the_home_is_reported() {
    let v = violations(&Wrong {
        escape_home: true,
        ..Wrong::new()
    });
    assert!(v.contains("not a path inside the home"), "{v}");
}

#[test]
fn capabilities_that_claim_interactive_without_launch_support_are_reported() {
    // Claims interactive; the inner fake refuses it, so launch fails.
    let v = violations(&Wrong {
        lie_interactive: true,
        ..Wrong::new()
    });
    assert!(v.contains("launch Interactive failed"), "{v}");
}

#[test]
fn an_adapter_without_permission_prompts_that_sets_them_up_is_reported() {
    // Without the capability and without the directory, the fake is right.
    let mut honest = FakeAgent::interactive();
    honest.capabilities.permission_prompts = false;
    check_adapter(&honest, &fixtures()).unwrap();

    // It says it has no prompts, but its launch still sets up the directory nobody watches.
    let v = violations(&Wrong {
        inner: FakeAgent::interactive(),
        deny_prompts: true,
        ..Wrong::new()
    });
    assert!(v.contains("permission"), "{v}");
}

#[test]
fn an_adapter_without_usage_readings_that_has_a_usage_query_is_reported() {
    let v = violations(&Wrong {
        query_without_readings: true,
        ..Wrong::new()
    });
    assert!(v.contains("usage_query"), "{v}");
}

/// Every file under `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .flat_map(|e| {
            let path = e.unwrap().path();
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn no_comment_in_b42_agent_names_an_adapter_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = files(&root.join("src"));
    all.push(root.join("Cargo.toml"));
    let mut named = Vec::new();
    for path in all {
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            if line.contains("b42-agent-") || line.contains("b42_agent_") {
                named.push(format!("{}:{}: {line}", path.display(), n + 1));
            }
        }
    }
    assert!(named.is_empty(), "{named:#?}");
}
