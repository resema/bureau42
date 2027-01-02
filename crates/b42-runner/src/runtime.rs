//! Container runtime and token source, each behind a trait so tests use fakes.

use anyhow::{Context, Result, bail};
pub use b42_agent::RunMode;
use b42_agent::{AGENT_HOME, CredentialSpec};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};

/// A value that never shows in `Debug` or `Display`.
#[derive(Clone)]
pub struct Secret(String, Vec<String>);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Secret(s.into(), vec![])
    }
    pub fn with_forms(mut self, forms: Vec<String>) -> Self {
        self.1 = forms;
        self
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
    /// Replace every occurrence of the secret in `text`.
    pub fn redact(&self, text: &str) -> String {
        if self.0.is_empty() {
            text.to_owned()
        } else {
            self.1
                .iter()
                .filter(|s| !s.is_empty())
                .fold(text.replace(&self.0, "<redacted>"), |t, s| {
                    t.replace(s, "<redacted>")
                })
        }
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Where the credential comes from. Called only when a run starts.
pub trait TokenSource {
    fn token(&self) -> Result<Secret>;
}

/// A macOS Keychain item (`security find-generic-password`), named by the adapter's
/// [`CredentialSpec`].
pub struct Keychain {
    item: &'static str,
    label: &'static str,
}

impl Keychain {
    pub fn new(spec: &CredentialSpec) -> Keychain {
        Keychain {
            item: spec.keychain_item,
            label: spec.label,
        }
    }
}

impl TokenSource for Keychain {
    fn token(&self) -> Result<Secret> {
        let Some(token) = b42_store::keychain::read(self.item)? else {
            bail!(
                "no {} token: Keychain item {} is missing or empty",
                self.label,
                self.item
            );
        };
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
    /// The environment variable the CLI reads the token from (`CredentialSpec::env`).
    pub token_env: String,
    /// `uid:gid` the container runs as.
    pub user: String,
    /// The session id the runner chose. It does not say the run's mode: an interactive run
    /// of a CLI that takes no id has none ([`ContainerRuntime::start_in`]).
    pub session_id: Option<String>,
}

impl ContainerSpec {
    pub fn interactive(&self) -> bool {
        self.session_id.is_some()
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
    /// Freeze the container, so the host can read the clone while nothing writes it (#455).
    /// The default is for fakes, which have no process to freeze.
    async fn pause(&mut self) -> Result<()> {
        Ok(())
    }
    /// Undo `pause`.
    async fn unpause(&mut self) -> Result<()> {
        Ok(())
    }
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
    /// [`ContainerRuntime::start`] told the run's mode, which the spec does not say: an
    /// interactive run may have no session id (ADR-0069).
    /// The default is for runtimes that treat both modes alike.
    async fn start_in(&self, spec: &ContainerSpec, _mode: RunMode) -> Result<Self::Running> {
        self.start(spec).await
    }
    /// Remove a container by name, running or not; absent is not an error. Used for the
    /// containers of runs a restarted daemon lost.
    async fn remove_container(&self, _name: &str) -> Result<()> {
        Ok(())
    }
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
    ///
    /// The spec alone does not say the mode: a spec without a session id gives the headless
    /// arguments. A run is started with [`ContainerRuntime::start_in`].
    pub fn run_args(spec: &ContainerSpec) -> Vec<String> {
        Self::args(spec, spec.interactive())
    }

    fn args(spec: &ContainerSpec, interactive: bool) -> Vec<String> {
        // Interactive (ADR-0009): detached with a TTY and stdin, kept until the runner removed it.
        let mode: &[&str] = if interactive {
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
            format!("HOME={AGENT_HOME}"),
            format!("UV_CACHE_DIR={AGENT_HOME}/.cache/uv"),
            "GIT_AUTHOR_NAME=bureau42-agent".to_owned(),
            "GIT_AUTHOR_EMAIL=agent@bureau42.local".to_owned(),
            "GIT_COMMITTER_NAME=bureau42-agent".to_owned(),
            "GIT_COMMITTER_EMAIL=agent@bureau42.local".to_owned(),
        ] {
            a.extend(["-e".into(), e]);
        }
        a.extend(["-e".into(), spec.token_env.clone()]);
        a.extend([
            "-v".into(),
            format!("{}:/work", spec.work_dir.display()),
            "-v".into(),
            format!("{}:/context:ro", spec.context_dir.display()),
            "-v".into(),
            format!("{}:{AGENT_HOME}", spec.home_dir.display()),
            "-w".into(),
            "/work".into(),
        ]);
        // A repository's image is one built on this host: never fetch one of that name.
        if spec.image.starts_with("b42-") {
            a.push("--pull=never".into());
        }
        a.push(spec.image.clone());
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
        let mode = if spec.interactive() {
            RunMode::Interactive
        } else {
            RunMode::Headless
        };
        self.start_in(spec, mode).await
    }

    async fn start_in(&self, spec: &ContainerSpec, mode: RunMode) -> Result<DockerRun> {
        let interactive = mode == RunMode::Interactive;
        if interactive {
            // `docker run -d` prints the container id and returns; the session lives on in the
            // container, the pane attaches to it.
            let out = Command::new("docker")
                .args(Self::args(spec, interactive))
                .env(&spec.token_env, spec.token.expose())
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
            .args(Self::args(spec, interactive))
            .env(&spec.token_env, spec.token.expose())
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

    async fn pause(&mut self) -> Result<()> {
        let out = self.docker(&["pause", &self.name]).await?;
        if !out.status.success() {
            bail!(
                "docker pause failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(())
    }

    async fn unpause(&mut self) -> Result<()> {
        let out = self.docker(&["unpause", &self.name]).await?;
        if !out.status.success() {
            bail!(
                "docker unpause failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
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
