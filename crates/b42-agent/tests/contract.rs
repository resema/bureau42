//! The contract suite against `FakeAgent`, and against deliberately wrong adapters: each must
//! be reported, and by the right check.

use anyhow::Result;
use b42_agent::contract::{Fixtures, check_adapter};
use b42_agent::fake::{FAKE_STREAM, FakeAgent};
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PermissionPrompt, RunMode, SessionRef, StepRequest, Usage,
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
    check_adapter(&FakeAgent::headless(), &fixtures()).unwrap();
    check_adapter(&FakeAgent::interactive(), &fixtures()).unwrap();
}

/// A wrapper that changes one thing about the fake and passes the rest through.
struct Wrong {
    inner: FakeAgent,
    leak_on_argv: bool,
    lie_interactive: bool,
    escape_home: bool,
    double_count: bool,
}

impl Wrong {
    fn new() -> Self {
        Wrong {
            inner: FakeAgent::headless(),
            leak_on_argv: false,
            lie_interactive: false,
            escape_home: false,
            double_count: false,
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
        c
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
    fn transcript(&self, home: &Path, s: &SessionRef) -> Option<PathBuf> {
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
