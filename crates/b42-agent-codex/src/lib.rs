//! Codex CLI as an [`AgentCli`] (ADR-0016, design `docs/design/codex-cli-adapter.md`): headless
//! only, `codex exec --json`, the container being the sandbox. Facts about Codex come from
//! `codex --version` (0.180.0) and `codex exec --help`; the event format and the auth variable
//! from the public docs (see `decode`). Anything not seen on a real run is marked `ASSUMPTION`.

pub mod decode;
pub mod launch;
pub mod render;
mod session;

use anyhow::{Result, bail};
use b42_agent::{
    AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
    RunMode, SessionArg, StepRequest,
};
use std::path::{Path, PathBuf};

/// The environment variable `codex exec` reads an API key from, for one run (Q2 A).
pub const KEY_ENV: &str = "CODEX_API_KEY";
/// The macOS Keychain item holding the API key. The owner stores it once:
/// `security add-generic-password -s bureau42-codex-api-key -a "$USER" -w` (prompts for the
/// value; never put the key on the command line).
pub const KEYCHAIN_ITEM: &str = "bureau42-codex-api-key";

/// The model a step gets when the config names none: empty, so Codex uses its own default.
pub const DEFAULT_MODEL: &str = "";
/// ASSUMPTION: `medium` is a value `codex exec --effort` accepts (the help shows only "high"
/// as an example).
pub const DEFAULT_EFFORT: &str = "medium";

pub struct CodexAgent {
    window: Option<(u32, u32)>,
}

// Preserve the unit adapter spelling for existing API-key callers.
#[allow(non_upper_case_globals)]
pub const CodexAgent: CodexAgent = CodexAgent { window: None };

impl CodexAgent {
    pub fn plan(runs: u32, hours: u32) -> Self {
        Self {
            window: Some((runs, hours)),
        }
    }
}

mod login;

impl AgentCli for CodexAgent {
    fn with_plan(&self, runs: u32, hours: u32) -> Option<std::sync::Arc<dyn AgentCli>> {
        Some(std::sync::Arc::new(Self::plan(runs, hours)))
    }

    fn run_window(&self) -> Option<(u32, u32)> {
        self.window
    }

    fn run_login(&self) -> Result<Option<String>> {
        self.window.map(|_| login::snapshot()).transpose()
    }

    fn id(&self) -> AgentId {
        AgentId("codex")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: false,
            permission_prompts: false,
            usage_readings: false,
            chooses_session_id: false,
            billed_per_token: self.window.is_none(),
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        (DEFAULT_MODEL, DEFAULT_EFFORT)
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        if self.window.is_some() {
            &["chatgpt.com"]
        } else {
            &["api.openai.com"]
        }
    }

    fn login_forms(&self, login: &str) -> Vec<String> {
        if self.window.is_some() {
            login::forms(login)
        } else {
            vec![]
        }
    }

    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        if mode == RunMode::Interactive {
            bail!("the codex adapter runs headless only (Q6 A); set B42_RUN_MODE=headless");
        }
        let mut launch = Launch {
            command: launch::exec_command(&req.prompt, &req.model, &req.effort),
            dirs: vec![],
            files: vec![launch::config_file()],
        };
        if self.window.is_some() {
            login::prepare(&mut launch);
        }
        Ok(launch)
    }

    fn credential(&self) -> CredentialSpec {
        if self.window.is_some() {
            return CredentialSpec {
                env: login::ENV,
                keychain_item: "unused-host-login",
                label: "ChatGPT login",
            };
        }
        CredentialSpec {
            env: KEY_ENV,
            keychain_item: KEYCHAIN_ITEM,
            label: "Codex API key",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(decode::CodexDecoder::new(self.window.is_some()))
    }

    fn transcript(&self, _home: &Path, _session: SessionArg<'_>) -> Option<PathBuf> {
        None
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        // Never reached: no permission prompts without the capability.
        PermissionPrompt {
            tool: "codex".into(),
            summary: "codex".into(),
            detail: request.to_owned(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        render::render_line(line)
    }
}
