//! Container runtime and token source, each behind a trait so tests use fakes.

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
}

#[allow(async_fn_in_trait)]
pub trait ContainerRuntime {
    type Running: RunningContainer;
    async fn start(&self, spec: &ContainerSpec) -> Result<Self::Running>;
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

/// Runs containers with the `docker` CLI.
pub struct DockerCli;

impl DockerCli {
    /// The `docker run` arguments. The token is passed by name only: its value goes
    /// through the child's environment, never the command line.
    pub fn run_args(spec: &ContainerSpec) -> Vec<String> {
        let mut a: Vec<String> = [
            "run",
            "--rm",
            "--init",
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
        .map(String::from)
        .into();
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

    async fn start(&self, spec: &ContainerSpec) -> Result<DockerRun> {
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
            child,
            lines: stdout.lines(),
            stderr_task: Some(stderr_task),
        })
    }
}

pub struct DockerRun {
    name: String,
    child: Child,
    lines: tokio::io::Lines<BufReader<ChildStdout>>,
    stderr_task: Option<tokio::task::JoinHandle<String>>,
}

impl RunningContainer for DockerRun {
    async fn next_line(&mut self) -> Result<Option<String>> {
        self.lines.next_line().await.context("reading agent output")
    }

    async fn kill(&mut self) -> Result<()> {
        let out = Command::new("docker")
            .args(["kill", &self.name])
            .output()
            .await
            .context("cannot run `docker kill`")?;
        if !out.status.success() {
            // The container may already be gone; make sure the client dies too.
            let _ = self.child.kill().await;
        }
        Ok(())
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        let status = self.child.wait().await.context("waiting for docker")?;
        let stderr_tail = match self.stderr_task.take() {
            Some(t) => t.await.unwrap_or_default(),
            None => String::new(),
        };
        Ok(ContainerExit {
            code: status.code().unwrap_or(-1),
            stderr_tail,
        })
    }
}
