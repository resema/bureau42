//! The `kimi -p` command line and the run's Kimi home: `.kimi-code/config.toml` and the prompt
//! file.

use crate::KEY_ENV;
use b42_agent::{AGENT_HOME, HomeFile};

/// The run's `.kimi-code/config.toml`. The CLI reads its config from `$HOME/.kimi-code` (the
/// runner sets `HOME` to the run's home; `KIMI_CODE_HOME` stays unset), declaring the Moonshot
/// provider with `api_key_env`, so the key travels in the container's environment — never in a
/// file — and is read per request. `telemetry = false` is the persistent equivalent of
/// `KIMI_DISABLE_TELEMETRY=1`, which the runner cannot pass (`Launch` has no env mechanism;
/// the container's environment carries the credential only). `KIMI_CODE_NO_AUTO_UPDATE=1` has
/// no config-file equivalent found in the docs, so update checks cannot be disabled for a run.
///
/// Source: <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/providers.html>,
/// <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/env-vars.html> and
/// <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/config-files.html> (checked
/// 2026-12-31); the provider and the `kimi-k3` alias ran a real prompt on this machine.
pub fn config_file() -> HomeFile {
    HomeFile {
        rel: ".kimi-code/config.toml".into(),
        content: format!(
            "telemetry = false\n\
             default_model = \"kimi-k3\"\n\
             \n\
             [providers.moonshot]\n\
             type = \"kimi\"\n\
             base_url = \"https://api.moonshot.ai/v1\"\n\
             api_key_env = \"{KEY_ENV}\"\n\
             \n\
             [models.\"kimi-k3\"]\n\
             provider = \"moonshot\"\n\
             model = \"kimi-k3\"\n\
             max_context_size = 1048576\n"
        ),
        executable: false,
    }
}

/// The run's plan-mode `.kimi-code/config.toml`: the Kimi Code managed service the membership
/// pays for, reading the snapshot from `B42_KIMI_LOGIN` per request — `api_key_env` is the
/// documented credential source for a provider, and this exact shape ran a real `kimi -p`
/// prompt against the membership on this machine (2027-01-01). The provider is the one
/// `/login` writes (`type = "kimi"` on `https://api.kimi.ai/coding/v1`) and the model the
/// membership serves on every tier, `kimi-for-coding`
/// (<https://www.kimi.com/code/docs/en/third-party-tools/other-coding-agents.html>, checked
/// 2027-01-01). No `api_key` and no `oauth` block: the credential is the environment only.
pub fn plan_config_file() -> HomeFile {
    HomeFile {
        rel: ".kimi-code/config.toml".into(),
        content: "telemetry = false\n\
             default_model = \"kimi-code/kimi-for-coding\"\n\
             \n\
             [providers.\"managed:kimi-code\"]\n\
             type = \"kimi\"\n\
             base_url = \"https://api.kimi.ai/coding/v1\"\n\
             api_key_env = \"B42_KIMI_LOGIN\"\n\
             \n\
             [models.\"kimi-code/kimi-for-coding\"]\n\
             provider = \"managed:kimi-code\"\n\
             model = \"kimi-for-coding\"\n\
             max_context_size = 1048576\n"
            .into(),
        executable: false,
    }
}

/// The prompt as a home file, read with `-p --file`: on 2.11.1 a prompt argument starting with
/// `-` is read as an option (verified: `kimi -p -- ...` fails with "unknown command"), and the
/// runner starts the container with stdin closed, so `--stdin` reads nothing. A file is the one
/// prompt source that cannot be misparsed.
pub fn prompt_file(prompt: &str) -> HomeFile {
    HomeFile {
        rel: ".kimi-code/prompt.md".into(),
        content: prompt.to_owned(),
        executable: false,
    }
}

/// The prompt file's path inside the container: [`AGENT_HOME`] is where the run's home is
/// mounted.
pub fn prompt_path() -> String {
    format!("{AGENT_HOME}/.kimi-code/prompt.md")
}

/// `kimi -p --output-format stream-json` for one headless step. Flags as `kimi --help` shows
/// them for 2.11.1 (verified there and on a real run):
///
/// - `-p --file <path>`: one prompt non-interactively; `-p` alone takes auto permissions, so no
///   approval flag is needed or allowed (`-p` conflicts with `--yolo`/`--auto`/`--plan`).
/// - `--output-format stream-json`: stdout as JSON lines; thinking and tool progress stay on
///   stderr.
///
/// An empty `model` leaves `-m` out: the home config's `default_model` decides. No credential is
/// ever an argument: `KIMI_API_KEY` travels in the container's environment. The prompt is not an
/// argument either: it is the [`prompt_file`] the command reads.
pub fn print_command(model: &str) -> Vec<String> {
    let mut c: Vec<String> = [
        "kimi",
        "-p",
        "--file",
        &prompt_path(),
        "--output-format",
        "stream-json",
    ]
    .map(String::from)
    .into();
    if !model.is_empty() {
        c.extend(["-m".to_owned(), model.to_owned()]);
    }
    c
}
