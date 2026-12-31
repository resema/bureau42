//! Claude Code as an [`AgentCli`] (ADR-0016): its command lines, the files it needs in its
//! home, its token, its permission hook and status line, its session transcript and its
//! stream-json output. Moved out of `b42-runner` without a change of behaviour.

pub mod launch;
pub mod limit;
pub mod permission;
pub mod plan_usage;
pub mod rate_limits;
pub mod render;
pub mod session;
pub mod usage;

use anyhow::{Result, bail};
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, HomeFile, Launch,
    PERMISSION_DIR_REL, PermissionPrompt, RunMode, SessionArg, StepRequest, UsageQuery,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The environment variable Claude Code reads its OAuth token from.
pub const TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// The macOS Keychain item holding that token.
pub const KEYCHAIN_ITEM: &str = "bureau42-claude-token";
/// The model a step gets when the config names none.
pub const DEFAULT_MODEL: &str = "claude-sonnet-5-6";
/// The effort a step gets when the config names none.
pub const DEFAULT_EFFORT: &str = "medium";

pub struct ClaudeAgent;

/// The CLI's own config in the run's home.
fn config_file() -> HomeFile {
    HomeFile {
        rel: ".claude.json".into(),
        content: launch::claude_config_json(),
        executable: false,
    }
}

impl AgentCli for ClaudeAgent {
    fn id(&self) -> AgentId {
        AgentId("claude")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: true,
            permission_prompts: true,
            usage_readings: true,
            chooses_session_id: true,
            billed_per_token: false,
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        (DEFAULT_MODEL, DEFAULT_EFFORT)
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &["api.anthropic.com"]
    }

    /// The OAuth token is one plain string: no further form.
    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn restricted_launch(&self, req: &StepRequest) -> Result<Launch> {
        Ok(Launch {
            command: launch::claude_decide_command(&req.prompt, &req.model, &req.effort),
            dirs: vec![".claude".into()],
            files: vec![config_file()],
        })
    }

    fn restricted_start_ok(&self, first_line: &str) -> bool {
        launch::is_decide_init_line(first_line)
    }

    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        let config = config_file();
        match mode {
            RunMode::Headless => Ok(Launch {
                command: launch::claude_command(&req.prompt, &req.model, &req.effort),
                dirs: vec![".claude".into()],
                files: vec![config],
            }),
            RunMode::Interactive => {
                let Some(session) = &req.session else {
                    bail!("an interactive Claude run needs a session id");
                };
                Ok(Launch {
                    command: launch::claude_interactive_command(
                        &req.prompt,
                        &req.model,
                        &req.effort,
                        &session.0,
                    ),
                    dirs: vec![".claude".into(), PERMISSION_DIR_REL.into()],
                    files: vec![
                        HomeFile {
                            rel: permission::HOOK_REL.into(),
                            content: permission::HOOK_SCRIPT.to_owned(),
                            executable: true,
                        },
                        HomeFile {
                            rel: rate_limits::SCRIPT_REL.into(),
                            content: rate_limits::SCRIPT.to_owned(),
                            executable: true,
                        },
                        config,
                    ],
                })
            }
        }
    }

    /// Headless runs skip the permissions and have no list.
    fn allow_tools(&self, command: &mut Vec<String>, tools: &[String]) {
        if let Some(i) = command.iter().position(|a| a == "--allowedTools") {
            command.splice(i + 1..i + 1, tools.iter().cloned());
        }
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: TOKEN_ENV,
            keychain_item: KEYCHAIN_ITEM,
            label: "Claude",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(ClaudeDecoder::default())
    }

    /// Claude runs under the caller's id: without one there is no file to name.
    fn transcript(&self, home: &Path, session: SessionArg<'_>) -> Option<PathBuf> {
        session::find_session_file(home, &session?.0)
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        Some(rate_limits::FILE_REL)
    }

    fn usage_query(&self) -> Option<UsageQuery> {
        Some(plan_usage::query())
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        permission::prompt(request)
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        render::render_line(line)
    }
}

/// Reads stream-json lines (headless stdout) and session JSONL lines (interactive) alike: both
/// carry the same `assistant` entries.
#[derive(Default)]
pub struct ClaudeDecoder {
    dedup: usage::UsageDedup,
    session: session::SessionState,
}

impl EventDecoder for ClaudeDecoder {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        let mut events = Vec::new();
        if let Some(u) = self.dedup.delta(&v) {
            events.push(AgentEvent::Usage(u));
        }
        let s = self.session.feed(&v);
        match s.turn_ended {
            Some(true) => events.push(AgentEvent::TurnEnded),
            Some(false) => events.push(AgentEvent::TurnResumed),
            None => {}
        }
        if let Some(id) = s.background_started {
            events.push(AgentEvent::BackgroundStarted(id));
        }
        events.extend(
            s.background_ended
                .into_iter()
                .map(AgentEvent::BackgroundEnded),
        );
        if let Some(t) = s.typed_text {
            events.push(AgentEvent::UserText(t));
        }
        if let Some(reset) = limit::usage_limit(&v) {
            events.push(AgentEvent::UsageLimit(reset));
        }
        events
    }
}
