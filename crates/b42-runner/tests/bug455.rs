//! Bug #455 (restart of #221): a step that has committed its result is thrown away when the
//! time limit hits while it finishes the handoff.
mod common;
use anyhow::Result;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::FakeToken;
use b42_runner::{
    ContainerExit, ContainerRuntime, ContainerSpec, RunMode, RunRequest, RunningContainer, Step,
    StepSpec, run_step,
};
use common::{git, remote, test_db};
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::Instant;

/// The step limit of the test: the 1200 s of the issue, scaled down.
const LIMIT: Duration = Duration::from_secs(6);
/// Well before the limit, so that a loaded host cannot push the commit past it.
const COMMIT_AT: Duration = Duration::from_secs(2);
/// Just after the limit.
const HANDOFF_AT: Duration = Duration::from_millis(6100);

/// An agent that commits before the limit and writes its handoff just after it.
struct LateHandoff;

struct LateRun {
    work: PathBuf,
    started: Instant,
    committed: bool,
    done: bool,
    killed: bool,
}

impl ContainerRuntime for LateHandoff {
    type Running = LateRun;

    async fn start(&self, spec: &ContainerSpec) -> Result<LateRun> {
        Ok(LateRun {
            work: spec.work_dir.clone(),
            started: Instant::now(),
            committed: false,
            done: false,
            killed: false,
        })
    }
}

impl RunningContainer for LateRun {
    /// Prints nothing. Safe to drop and call again: the state changes only after a sleep.
    async fn next_line(&mut self) -> Result<Option<String>> {
        if self.killed || self.done {
            return Ok(None);
        }
        if !self.committed {
            tokio::time::sleep_until(self.started + COMMIT_AT).await;
            std::fs::write(self.work.join("fix.txt"), "the fix")?;
            git(&self.work, &["add", "-A"]);
            git(&self.work, &["commit", "-qm", "agent commit"]);
            self.committed = true;
        }
        tokio::time::sleep_until(self.started + HANDOFF_AT).await;
        std::fs::write(self.work.join("handoff.md"), "# handoff")?;
        git(&self.work, &["add", "-A"]);
        git(&self.work, &["commit", "-q", "--amend", "--no-edit"]);
        self.done = true;
        Ok(None)
    }

    async fn kill(&mut self) -> Result<()> {
        self.killed = true;
        Ok(())
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        Ok(ContainerExit {
            code: if self.killed { 137 } else { 0 },
            stderr_tail: String::new(),
        })
    }
}

#[tokio::test]
async fn bug455_a_committed_step_gets_to_finish_its_handoff() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "fix it");
    spec.mode = RunMode::Headless;
    spec.wall_timeout = LIMIT;
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };

    let o = run_step(
        &db.pool,
        &LateHandoff,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
    )
    .await
    .unwrap();

    assert_eq!(o.commits.len(), 1, "the agent committed before the limit");
    assert_eq!(
        (o.status.as_str(), o.exit_reason.as_deref()),
        ("succeeded", None),
        "a committed step is not counted as timed out"
    );
    assert!(
        o.files_changed.iter().any(|f| f == "handoff.md"),
        "the handoff is part of the result: {:?}",
        o.files_changed
    );
}
