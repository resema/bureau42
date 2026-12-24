//! Container runtime and token source, each behind a trait so tests use fakes.

use crate::{permission, rate_limits};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};

pub const TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// A value that never shows in `Debug` or `Display`.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Secret(s.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
    /// Replace every occurrence of the secret in `text`.
    pub fn redact(&self, text: &str) -> String {
        if self.0.is_empty() {
            text.to_owned()
        } else {
            text.replace(&self.0, "<redacted>")
        }
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Where the Claude token comes from. Called only when a run starts.
pub trait TokenSource {
    fn token(&self) -> Result<Secret>;
}

/// macOS Keychain item `bureau42-claude-token`.
pub struct KeychainToken;

impl TokenSource for KeychainToken {
    fn token(&self) -> Result<Secret> {
        let out = std::process::Command::new("security")
            .args(["find-generic-password", "-s", "bureau42-claude-token", "-w"])
            .output()
            .context("cannot run `security`")?;
        let token = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !out.status.success() || token.is_empty() {
            bail!("no Claude token: Keychain item bureau42-claude-token is missing or empty");
        }
        Ok(Secret::new(token))
    }
}

/// Everything a container run needs.
#[derive(Debug, Clone)]
pub struct ContainerSpec {
    pub name: String,
    pub image: String,
    /// Host dir mounted read-write at /work (the working dir).
    pub work_dir: PathBuf,
    /// Host dir mounted read-only at /context.
    pub context_dir: PathBuf,
    /// Host dir mounted at the agent's HOME.
    pub home_dir: PathBuf,
    /// The command inside the container (no shell).
    pub command: Vec<String>,
    pub token: Secret,
    /// `uid:gid` the container runs as.
    pub user: String,
    /// `Some` for an interactive run (ADR-0009): the Claude session id. The container then
    /// has a TTY, is detached and kept (not `--rm`) until the result is collected.
    pub session_id: Option<String>,
}

impl ContainerSpec {
    pub fn interactive(&self) -> bool {
        self.session_id.is_some()
    }
}

/// How a step's Claude session runs (ADR-0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunMode {
    /// `claude -p`, stream-json on stdout; what CI tests use.
    #[default]
    Headless,
    /// An interactive session attached to the run's pane; the owner can type into it.
    Interactive,
}

impl RunMode {
    /// `$B42_RUN_MODE`: `interactive` or `headless`.
    /// ASSUMPTION: the default stays `headless` until a real interactive run was done.
    pub fn from_env() -> RunMode {
        match std::env::var("B42_RUN_MODE").as_deref() {
            Ok("interactive") => RunMode::Interactive,
            _ => RunMode::Headless,
        }
    }
}

/// Seconds without a new session line, after the last turn ended, before an interactive run
/// is over: `$B42_IDLE_GRACE_S`. ASSUMPTION: 30 s.
pub fn idle_grace_from_env() -> std::time::Duration {
    let s = std::env::var("B42_IDLE_GRACE_S")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(30);
    std::time::Duration::from_secs(s)
}

#[derive(Debug, Clone)]
pub struct ContainerExit {
    pub code: i32,
    /// The tail of stderr, for the error message.
    pub stderr_tail: String,
}

#[allow(async_fn_in_trait)]
pub trait RunningContainer: Send {
    /// The next stdout line; `None` at end of output.
    async fn next_line(&mut self) -> Result<Option<String>>;
    /// Stop the container now.
    async fn kill(&mut self) -> Result<()>;
    async fn wait(&mut self) -> Result<ContainerExit>;
    /// Interactive runs only: false once the container has exited on its own.
    async fn is_running(&mut self) -> Result<bool> {
        Ok(true)
    }
    /// Stop the container gracefully (`docker stop`); the default is `kill`.
    async fn stop(&mut self) -> Result<()> {
        self.kill().await
    }
    /// Remove a kept (interactive) container once the result is collected.
    async fn remove(&mut self) -> Result<()> {
        Ok(())
    }
}

#[allow(async_fn_in_trait)]
pub trait ContainerRuntime {
    type Running: RunningContainer;
    async fn start(&self, spec: &ContainerSpec) -> Result<Self::Running>;
    /// Remove a container by name, running or not; absent is not an error. Used for the
    /// containers of runs a restarted daemon lost.
    async fn remove_container(&self, _name: &str) -> Result<()> {
        Ok(())
    }
}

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

/// The name of the container of run `run_id`.
pub fn container_name(run_id: i64) -> String {
    format!("b42-run-{run_id}")
}

/// Runs containers with the `docker` CLI.
pub struct DockerCli;

impl DockerCli {
    /// The `docker run` arguments. The token is passed by name only: its value goes
    /// through the child's environment, never the command line.
    pub fn run_args(spec: &ContainerSpec) -> Vec<String> {
        // Interactive (ADR-0009): detached with a TTY and stdin, kept until the runner removed it.
        let mode: &[&str] = if spec.interactive() {
            &["-d", "-t", "-i", "--init"]
        } else {
            &["--rm", "--init"]
        };
        let mut a: Vec<String> = ["run"].map(String::from).into();
        a.extend(mode.iter().map(|s| (*s).to_owned()));
        a.extend(
            [
                "--name",
                &spec.name,
                "--cpus",
                "4",
                "--memory",
                "6g",
                "--pids-limit",
                "2048",
                "--user",
                &spec.user,
            ]
            .map(String::from),
        );
        for e in [
            "HOME=/home/claude",
            "UV_CACHE_DIR=/home/claude/.cache/uv",
            "GIT_AUTHOR_NAME=bureau42-agent",
            "GIT_AUTHOR_EMAIL=agent@bureau42.local",
            "GIT_COMMITTER_NAME=bureau42-agent",
            "GIT_COMMITTER_EMAIL=agent@bureau42.local",
        ] {
            a.extend(["-e".into(), e.into()]);
        }
        a.extend(["-e".into(), TOKEN_ENV.into()]);
        a.extend([
            "-v".into(),
            format!("{}:/work", spec.work_dir.display()),
            "-v".into(),
            format!("{}:/context:ro", spec.context_dir.display()),
            "-v".into(),
            format!("{}:/home/claude", spec.home_dir.display()),
            "-w".into(),
            "/work".into(),
            spec.image.clone(),
        ]);
        a.extend(spec.command.iter().cloned());
        a
    }
}

impl ContainerRuntime for DockerCli {
    type Running = DockerRun;

    async fn remove_container(&self, name: &str) -> Result<()> {
        // `rm -f` of a missing container fails; that is fine.
        Command::new("docker")
            .args(["rm", "-f", name])
            .output()
            .await
            .context("cannot run `docker rm`")?;
        Ok(())
    }

    async fn start(&self, spec: &ContainerSpec) -> Result<DockerRun> {
        if spec.interactive() {
            // `docker run -d` prints the container id and returns; the session lives on in the
            // container, the pane attaches to it.
            let out = Command::new("docker")
                .args(Self::run_args(spec))
                .env(TOKEN_ENV, spec.token.expose())
                .stdin(std::process::Stdio::null())
                .output()
                .await
                .context("cannot start `docker run`")?;
            if !out.status.success() {
                bail!(
                    "docker run failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            return Ok(DockerRun {
                name: spec.name.clone(),
                headless: None,
            });
        }
        let mut child = Command::new("docker")
            .args(Self::run_args(spec))
            .env(TOKEN_ENV, spec.token.expose())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("cannot start `docker run`")?;
        let stdout = BufReader::new(child.stdout.take().context("no stdout")?);
        let mut stderr = child.stderr.take().context("no stderr")?;
        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            let text = String::from_utf8_lossy(&buf).into_owned();
            let start = text.len().saturating_sub(2000);
            text[text.ceil_char_boundary(start)..].to_owned()
        });
        Ok(DockerRun {
            name: spec.name.clone(),
            headless: Some(Headless {
                child,
                lines: stdout.lines(),
                stderr_task: Some(stderr_task),
            }),
        })
    }
}

struct Headless {
    child: Child,
    lines: tokio::io::Lines<BufReader<ChildStdout>>,
    stderr_task: Option<tokio::task::JoinHandle<String>>,
}

/// A headless run has its `docker run` child and stdout; an interactive one is only a name.
pub struct DockerRun {
    name: String,
    headless: Option<Headless>,
}

impl DockerRun {
    async fn docker(&self, args: &[&str]) -> Result<std::process::Output> {
        Command::new("docker")
            .args(args)
            .output()
            .await
            .with_context(|| format!("cannot run `docker {}`", args.first().unwrap_or(&"")))
    }
}

impl RunningContainer for DockerRun {
    async fn next_line(&mut self) -> Result<Option<String>> {
        match &mut self.headless {
            Some(h) => h.lines.next_line().await.context("reading agent output"),
            // Interactive output is the pane's; the runner tails the session file instead.
            None => Ok(None),
        }
    }

    async fn kill(&mut self) -> Result<()> {
        let out = self.docker(&["kill", &self.name]).await?;
        if !out.status.success()
            && let Some(h) = &mut self.headless
        {
            // The container may already be gone; make sure the client dies too.
            let _ = h.child.kill().await;
        }
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        if self.headless.is_some() {
            return self.kill().await;
        }
        self.docker(&["stop", "--time", "10", &self.name]).await?;
        Ok(())
    }

    async fn is_running(&mut self) -> Result<bool> {
        if self.headless.is_some() {
            return Ok(true);
        }
        let out = self
            .docker(&["inspect", "-f", "{{.State.Running}}", &self.name])
            .await?;
        Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true")
    }

    async fn remove(&mut self) -> Result<()> {
        if self.headless.is_none() {
            self.docker(&["rm", "-f", &self.name]).await?;
        }
        Ok(())
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        if let Some(h) = &mut self.headless {
            let status = h.child.wait().await.context("waiting for docker")?;
            let stderr_tail = match h.stderr_task.take() {
                Some(t) => t.await.unwrap_or_default(),
                None => String::new(),
            };
            return Ok(ContainerExit {
                code: status.code().unwrap_or(-1),
                stderr_tail,
            });
        }
        let out = self.docker(&["wait", &self.name]).await?;
        let code = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(-1);
        Ok(ContainerExit {
            code,
            stderr_tail: String::new(),
        })
    }
}
