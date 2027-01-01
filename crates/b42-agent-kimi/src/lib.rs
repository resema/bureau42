//! Kimi Code CLI (`kimi`) as an [`AgentCli`] (F367, design
//! `docs/design/kimi-cli-adapter.md`): headless only, `kimi -p --output-format stream-json`, the
//! container being the sandbox. Facts about Kimi come from `kimi --help` (2.11.1) on this
//! machine, one real recorded run (see `tests/fixtures/`) and the public docs cited in
//! `launch` and `decode`. Anything not seen on a real run is marked `ASSUMPTION`.

pub mod decode;
pub mod launch;
pub mod render;

use anyhow::{Result, bail};
use b42_agent::{
    AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
    RunMode, SessionArg, StepRequest,
};
use std::path::{Path, PathBuf};

/// The environment variable the home config's `api_key_env` reads the API key from, for one run:
/// the provider is declared with `api_key_env = "KIMI_API_KEY"` in `.kimi-code/config.toml`, so the
/// key is read from this variable per request.
pub const KEY_ENV: &str = "KIMI_API_KEY";
/// The macOS Keychain item holding the API key. The owner stores it once:
/// `security add-generic-password -s bureau42-kimi-api-key -a "$USER" -w` (prompts for the
/// value; never put the key on the command line).
pub const KEYCHAIN_ITEM: &str = "bureau42-kimi-api-key";

/// The model a step gets when the config names none: empty, so the home config's `default_model`
/// (`kimi-k3`, an alias of Moonshot's `kimi-k3` on `https://api.moonshot.ai/v1`) decides.
pub const DEFAULT_MODEL: &str = "";
/// Kimi has no effort flag (`kimi --help` 2.11.1 shows none); empty leaves nothing to pass.
pub const DEFAULT_EFFORT: &str = "";

pub struct KimiAgent;

impl AgentCli for KimiAgent {
    fn id(&self) -> AgentId {
        AgentId("kimi")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: false,
            permission_prompts: false,
            usage_readings: false,
            chooses_session_id: false,
            billed_per_token: true,
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        (DEFAULT_MODEL, DEFAULT_EFFORT)
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &["api.moonshot.ai"]
    }

    /// The API key is one plain string: no further form.
    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        if mode == RunMode::Interactive {
            bail!("the kimi adapter runs headless only; set B42_RUN_MODE=headless");
        }
        Ok(Launch {
            command: launch::print_command(&req.model),
            dirs: vec![],
            files: vec![launch::config_file(), launch::prompt_file(&req.prompt)],
        })
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: KEY_ENV,
            keychain_item: KEYCHAIN_ITEM,
            label: "Kimi API key",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(decode::KimiDecoder::default())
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
            tool: "kimi".into(),
            summary: "kimi".into(),
            detail: request.to_owned(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        render::render_line(line)
    }
}
