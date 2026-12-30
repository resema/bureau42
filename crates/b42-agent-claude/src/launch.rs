//! Claude Code's command lines and the settings it is started with.

use crate::{permission, rate_limits};

/// The spike's `claude -p` command: headless, stream-json, no MCP, no sub-agents or web.
pub fn claude_command(prompt: &str, model: &str, effort: &str) -> Vec<String> {
    let mut c: Vec<String> = ["claude", "-p"].map(String::from).into();
    c.push(prompt.to_owned());
    for a in [
        "--model",
        model,
        "--effort",
        effort,
        "--output-format",
        "stream-json",
        "--verbose",
        "--dangerously-skip-permissions",
        "--strict-mcp-config",
        "--setting-sources",
        "project",
        "--disallowedTools",
        "Agent",
        "WebFetch",
        "WebSearch",
    ] {
        c.push(a.to_owned());
    }
    c
}

/// The only tools the deciding run has (ADR-0035 point 6).
const DECIDE_TOOLS: &[&str] = &["Read", "Glob", "Grep", "Write"];

/// The command of the deciding run (ADR-0035 point 6): print mode, permission mode
/// `default`, so a call that would ask is refused; no repository settings; the one file it may
/// write is its proposal.
pub fn claude_decide_command(prompt: &str, model: &str, effort: &str) -> Vec<String> {
    let mut c: Vec<String> = ["claude", "-p"].map(String::from).into();
    c.push(prompt.to_owned());
    for a in [
        "--model",
        model,
        "--effort",
        effort,
        "--output-format",
        "stream-json",
        "--verbose",
        "--permission-mode",
        "default",
        "--strict-mcp-config",
        // The run's home holds no settings.
        "--setting-sources",
        "user",
        "--add-dir",
        "/context",
        "--tools",
    ] {
        c.push(a.to_owned());
    }
    c.extend(DECIDE_TOOLS.iter().map(|t| (*t).to_owned()));
    for a in [
        "--allowedTools",
        "Edit(//work/.b42/decide.json)",
        "--disallowedTools",
        "Bash",
        "Agent",
        "WebFetch",
        "WebSearch",
        "NotebookEdit",
    ] {
        c.push(a.to_owned());
    }
    c
}

/// Whether `line` is the CLI's init line of a run with no tool beyond [`DECIDE_TOOLS`] in
/// permission mode `default`.
pub fn is_decide_init_line(line: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
        return false;
    };
    v["type"] == "system"
        && v["subtype"] == "init"
        && v["permissionMode"] == "default"
        && v["tools"].as_array().is_some_and(|tools| {
            tools
                .iter()
                .all(|t| t.as_str().is_some_and(|t| DECIDE_TOOLS.contains(&t)))
        })
}

/// What an interactive step may do without asking: edits (`acceptEdits`) and these tools.
/// Anything else asks in the run pane, where herdr shows the run as blocked and the owner
/// can answer. Owner's choice 2026-12-24, in place of `--dangerously-skip-permissions`, whose
/// warning an interactive session asks the owner to accept.
/// ASSUMPTION: the steps need no other program; a target repo's test command starts with
/// one of these (the demo's is `uv run pytest`).
pub const INTERACTIVE_ALLOWED_TOOLS: &[&str] = &[
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "Glob",
    "Grep",
    "TodoWrite",
    "Bash(git:*)",
    "Bash(uv:*)",
    "Bash(ls:*)",
    "Bash(cat:*)",
    "Bash(head:*)",
    "Bash(tail:*)",
    "Bash(wc:*)",
    "Bash(find:*)",
    "Bash(grep:*)",
    "Bash(diff:*)",
    "Bash(mkdir:*)",
    "Bash(cd:*)",
];

/// The interactive command: `claude` without `-p`, a known session id (so the runner finds the
/// session JSONL), the same model/effort/MCP flags as `claude_command`, and
/// `--permission-mode acceptEdits` with [`INTERACTIVE_ALLOWED_TOOLS`], `--add-dir /context` and
/// the permission hook (`--settings`, ADR-0010). The prompt is the
/// positional argument; it comes first because the tool flags take many values.
pub fn claude_interactive_command(
    prompt: &str,
    model: &str,
    effort: &str,
    session_id: &str,
) -> Vec<String> {
    let mut c: Vec<String> = ["claude"].map(String::from).into();
    c.push(prompt.to_owned());
    for a in [
        "--session-id",
        session_id,
        "--model",
        model,
        "--effort",
        effort,
        "--permission-mode",
        "acceptEdits",
        "--strict-mcp-config",
        "--setting-sources",
        "project",
        // The steps read their pack in /context, outside the working dir.
        "--add-dir",
        "/context",
        // The PermissionRequest hook that raises the owner's prompts as inbox items (ADR-0010).
        "--settings",
    ] {
        c.push(a.to_owned());
    }
    c.push(interactive_settings_json());
    c.push("--allowedTools".to_owned());
    c.extend(INTERACTIVE_ALLOWED_TOOLS.iter().map(|t| (*t).to_owned()));
    for a in ["--disallowedTools", "Agent", "WebFetch", "WebSearch"] {
        c.push(a.to_owned());
    }
    c
}

/// The JSON for `claude --settings`: the permission hook (ADR-0010) and the status line that
/// reports the plan's rate limits ([`rate_limits`]).
pub fn interactive_settings_json() -> String {
    let mut s: serde_json::Value =
        serde_json::from_str(&permission::settings_json()).expect("permission settings are JSON");
    s["statusLine"] = rate_limits::status_line_json();
    s.to_string()
}

/// The container's `~/.claude.json`: onboarding done and the working dir and the pack trusted,
/// so an interactive step meets no "do you trust this directory" dialog (`--add-dir /context`
/// asks one otherwise; SYS-44).
pub fn claude_config_json() -> String {
    serde_json::json!({
        "hasCompletedOnboarding": true,
        "projects": {
            "/work": {"hasTrustDialogAccepted": true},
            "/context": {"hasTrustDialogAccepted": true},
        },
    })
    .to_string()
}
