//! `FakeAgent`: an [`AgentCli`] for tests that needs no CLI. Its "output" is a tiny line
//! protocol, so a test scripts events without a recorded stream:
//!
//! - `usage <message-id> <input> <output>`: one message's usage; a repeated id counts once
//! - `turn-end`, `turn-resume`
//! - `typed <text>`: the owner typed into the session
//!
//! Anything else is ignored, as the real decoders ignore what they do not know.

use crate::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PERMISSION_DIR_REL, PermissionPrompt, RunMode, SessionArg, StepRequest, Usage,
};
use anyhow::{Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A scripted stream for the contract suite: message `m1` appears twice (a repeated message),
/// so it must count once. Totals: 2 turns, 30 input, 12 output.
pub const FAKE_STREAM: &str =
    "usage m1 10 5\nusage m1 10 5\nturn-end\nturn-resume\nusage m2 20 7\n";

#[derive(Debug, Clone, Copy)]
pub struct FakeAgent {
    pub capabilities: Capabilities,
}

impl FakeAgent {
    /// Headless only, like an adapter that has no interactive mode.
    pub fn headless() -> Self {
        FakeAgent {
            capabilities: Capabilities {
                interactive: false,
                permission_prompts: false,
                usage_readings: false,
                chooses_session_id: false,
                billed_per_token: false,
            },
        }
    }

    /// Interactive with a permission hook, as far as `launch` and the runner can tell.
    pub fn interactive() -> Self {
        FakeAgent {
            capabilities: Capabilities {
                interactive: true,
                permission_prompts: true,
                usage_readings: false,
                chooses_session_id: true,
                billed_per_token: false,
            },
        }
    }
}

impl AgentCli for FakeAgent {
    fn id(&self) -> AgentId {
        AgentId("fake")
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        ("fake-model", "medium")
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        let mut dirs = vec![PathBuf::from(".fake")];
        if mode == RunMode::Interactive {
            if !self.capabilities.interactive {
                bail!("the fake agent has no interactive mode");
            }
            if self.capabilities.chooses_session_id && req.session.is_none() {
                bail!("an interactive fake run needs a session id");
            }
            if self.capabilities.permission_prompts {
                dirs.push(PERMISSION_DIR_REL.into());
            }
        }
        Ok(Launch {
            command: vec!["fake-agent".into(), req.prompt.clone(), req.model.clone()],
            dirs,
            files: vec![],
        })
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: "FAKE_AGENT_TOKEN",
            keychain_item: "bureau42-fake-token",
            label: "Fake",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(FakeDecoder::default())
    }

    fn transcript(&self, _home: &Path, _session: SessionArg<'_>) -> Option<PathBuf> {
        None
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        PermissionPrompt {
            tool: "fake".into(),
            summary: request.into(),
            detail: request.into(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        vec![line.to_owned()]
    }
}

#[derive(Default)]
struct FakeDecoder {
    seen: HashSet<String>,
}

impl EventDecoder for FakeDecoder {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "usage" => {
                let mut f = rest.split(' ');
                let (Some(id), Some(Ok(input)), Some(Ok(output))) = (
                    f.next(),
                    f.next().map(str::parse::<u64>),
                    f.next().map(str::parse::<u64>),
                ) else {
                    return vec![];
                };
                if !self.seen.insert(id.to_owned()) {
                    return vec![];
                }
                vec![AgentEvent::Usage(Usage {
                    turns: 1,
                    input,
                    output,
                    ..Usage::default()
                })]
            }
            "turn-end" => vec![AgentEvent::TurnEnded],
            "turn-resume" => vec![AgentEvent::TurnResumed],
            "typed" => vec![AgentEvent::UserText(rest.to_owned())],
            _ => vec![],
        }
    }
}
