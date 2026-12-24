//! Fakes for tests: a container runtime that replays canned stream-json, and a fixed token.

use crate::runtime::{
    ContainerExit, ContainerRuntime, ContainerSpec, RunningContainer, Secret, TokenSource,
};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct FakeToken(pub String);

impl TokenSource for FakeToken {
    fn token(&self) -> Result<Secret> {
        Ok(Secret::new(self.0.clone()))
    }
}

/// Runs a closure when the "container" starts: it can play the agent and commit in `work_dir`.
pub type OnStart = Arc<dyn Fn(&ContainerSpec) + Send + Sync>;

#[derive(Clone, Default)]
pub struct FakeRuntime {
    pub lines: Vec<String>,
    pub exit_code: i32,
    /// After the lines, never end: the run only stops when it is killed.
    pub hang: bool,
    pub start_error: Option<String>,
    pub on_start: Option<OnStart>,
    pub starts: Arc<AtomicUsize>,
    pub kills: Arc<AtomicUsize>,
    pub specs: Arc<Mutex<Vec<ContainerSpec>>>,
    /// Interactive runs: lines the "session" appends to its JSONL under the mounted home, each
    /// after the given delay (the first line's delay counts from the start).
    pub session: Vec<(Duration, String)>,
    /// Interactive runs: the container exits by itself once the script is written.
    pub exit_after_script: bool,
    pub stops: Arc<AtomicUsize>,
    pub removes: Arc<AtomicUsize>,
    /// Names given to `remove_container` (lost runs).
    pub removed_names: Arc<Mutex<Vec<String>>>,
}

impl FakeRuntime {
    pub fn with_lines(lines: Vec<String>) -> Self {
        FakeRuntime {
            lines,
            ..Default::default()
        }
    }
    pub fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }
    pub fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }
    pub fn removes(&self) -> usize {
        self.removes.load(Ordering::SeqCst)
    }
    pub fn kills(&self) -> usize {
        self.kills.load(Ordering::SeqCst)
    }
}

pub struct FakeRun {
    lines: VecDeque<String>,
    exit_code: i32,
    hang: bool,
    killed: bool,
    kills: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    removes: Arc<AtomicUsize>,
    script: Option<tokio::task::JoinHandle<()>>,
    exit_after_script: bool,
    stopped: bool,
}

impl ContainerRuntime for FakeRuntime {
    type Running = FakeRun;

    async fn remove_container(&self, name: &str) -> Result<()> {
        self.removed_names.lock().unwrap().push(name.to_owned());
        Ok(())
    }

    async fn start(&self, spec: &ContainerSpec) -> Result<FakeRun> {
        if let Some(e) = &self.start_error {
            bail!("{e}");
        }
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.specs.lock().unwrap().push(spec.clone());
        if let Some(f) = &self.on_start {
            f(spec);
        }
        let script = spec.session_id.clone().map(|sid| {
            let dir = spec.home_dir.join(".claude/projects/-work");
            let lines = self.session.clone();
            tokio::spawn(async move {
                let _ = std::fs::create_dir_all(&dir);
                for (delay, line) in lines {
                    tokio::time::sleep(delay).await;
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(dir.join(format!("{sid}.jsonl")))
                    {
                        let _ = writeln!(f, "{line}");
                    }
                }
            })
        });
        Ok(FakeRun {
            stops: self.stops.clone(),
            removes: self.removes.clone(),
            script,
            exit_after_script: self.exit_after_script,
            stopped: false,
            lines: self.lines.iter().cloned().collect(),
            exit_code: self.exit_code,
            hang: self.hang,
            killed: false,
            kills: self.kills.clone(),
        })
    }
}

impl RunningContainer for FakeRun {
    async fn next_line(&mut self) -> Result<Option<String>> {
        if self.killed {
            return Ok(None);
        }
        match self.lines.pop_front() {
            Some(l) => Ok(Some(l)),
            None if self.hang => std::future::pending().await,
            None => Ok(None),
        }
    }

    async fn kill(&mut self) -> Result<()> {
        self.killed = true;
        self.kills.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        self.stopped = true;
        self.stops.fetch_add(1, Ordering::SeqCst);
        if let Some(s) = &self.script {
            s.abort();
        }
        Ok(())
    }

    async fn is_running(&mut self) -> Result<bool> {
        let script_done = self.script.as_ref().is_none_or(|s| s.is_finished());
        Ok(!(self.stopped || self.killed || (self.exit_after_script && script_done)))
    }

    async fn remove(&mut self) -> Result<()> {
        self.removes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        Ok(ContainerExit {
            code: if self.killed {
                137
            } else if self.stopped {
                143
            } else {
                self.exit_code
            },
            stderr_tail: String::new(),
        })
    }
}
