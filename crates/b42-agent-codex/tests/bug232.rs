//! Bug #232: a Codex run gets no config, so Codex writes `CODEX_API_KEY` into a shell snapshot
//! in the run's home and passes it to every command the model runs.
//!
//! This checks what `launch` gives the run, not what Codex then does: no Codex CLI runs here.
//! ASSUMPTION: the config is `.codex/config.toml` in the run's home (the runner sets `HOME` and
//! no `CODEX_HOME`).

use b42_agent::{AgentCli, RunMode, StepRequest};
use b42_agent_codex::{CodexAgent, KEY_ENV};

/// The value of the dotted `key` in the headless run's Codex config. It reads `[table]` headers,
/// `key = value` lines and arrays over several lines, which is all these settings need.
fn setting(key: &str) -> Option<String> {
    let launch = CodexAgent
        .launch(
            &StepRequest {
                prompt: "do the thing".into(),
                model: String::new(),
                effort: String::new(),
                session: None,
            },
            RunMode::Headless,
        )
        .unwrap();
    let config = launch
        .files
        .iter()
        .find(|f| f.rel.as_os_str() == ".codex/config.toml")
        .expect("the run gets no Codex config (.codex/config.toml)");

    let mut table = String::new();
    let mut lines = config.content.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if let Some(name) = line.strip_prefix('[') {
            table = format!("{}.", name.trim_end_matches(']'));
        } else if let Some((k, v)) = line.split_once('=')
            && format!("{table}{}", k.trim()) == key
        {
            let mut value = v.trim().to_owned();
            while value.starts_with('[') && !value.contains(']') {
                value.push_str(lines.next()?);
            }
            return Some(value);
        }
    }
    None
}

#[test]
fn a_run_takes_no_shell_snapshot() {
    assert_eq!(
        setting("features.shell_snapshot").as_deref(),
        Some("false"),
        "Codex would write the API key into $CODEX_HOME/shell_snapshots"
    );
}

#[test]
fn the_models_commands_do_not_get_the_key() {
    let exclude = setting("shell_environment_policy.exclude").unwrap_or_default();
    assert!(
        exclude.contains(&format!("\"{KEY_ENV}\"")),
        "{KEY_ENV} is not excluded from the commands' environment: {exclude:?}"
    );
}
