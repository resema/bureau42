//! Fakes for tests: a container runtime that replays canned stream-json, and a fixed token.

use crate::runtime::{
    ContainerExit, ContainerRuntime, ContainerSpec, RunningContainer, Secret, TokenSource,
};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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
}

impl ContainerRuntime for FakeRuntime {
    type Running = FakeRun;

    async fn start(&self, spec: &ContainerSpec) -> Result<FakeRun> {
        if let Some(e) = &self.start_error {
            bail!("{e}");
        }
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.specs.lock().unwrap().push(spec.clone());
        if let Some(f) = &self.on_start {
            f(spec);
        }
        Ok(FakeRun {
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

    async fn wait(&mut self) -> Result<ContainerExit> {
        Ok(ContainerExit {
            code: if self.killed { 137 } else { self.exit_code },
            stderr_tail: String::new(),
        })
    }
}
