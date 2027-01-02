//! #469: a run must not stay `running` past its step limit, whichever call to its container
//! stops answering.
mod common;
use anyhow::Result;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::FakeToken;
use b42_runner::runtime::{ContainerExit, ContainerRuntime, RunningContainer};
use b42_runner::{ContainerSpec, RunMode, RunRequest, Step, StepSpec, run_step};
use common::{remote, test_db};
use std::future::pending;
use std::time::Duration;

const LIMIT: Duration = Duration::from_millis(500);
/// Far past the limit: a run still going now is stuck.
const FAR_PAST: Duration = Duration::from_secs(10);

/// The container call that never answers.
#[derive(Clone, Copy, PartialEq)]
enum Stuck {
    /// `docker run -d`.
    Start,
    /// `docker inspect`, asked at every poll of an interactive run.
    IsRunning,
}

struct StuckRuntime(Stuck);
struct StuckRun(Stuck);

impl ContainerRuntime for StuckRuntime {
    type Running = StuckRun;

    async fn start(&self, _spec: &ContainerSpec) -> Result<StuckRun> {
        if self.0 == Stuck::Start {
            pending::<()>().await;
        }
        Ok(StuckRun(self.0))
    }
}

impl RunningContainer for StuckRun {
    async fn next_line(&mut self) -> Result<Option<String>> {
        Ok(None)
    }

    async fn kill(&mut self) -> Result<()> {
        Ok(())
    }

    async fn is_running(&mut self) -> Result<bool> {
        if self.0 == Stuck::IsRunning {
            pending::<()>().await;
        }
        Ok(true)
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        Ok(ContainerExit {
            code: 137,
            stderr_tail: String::new(),
        })
    }
}

/// The run ends near its limit, says why, and leaves no row `running`.
async fn ends_with_a_reason(stuck: Stuck) {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = RunMode::Interactive;
    spec.wall_timeout = LIMIT;
    // Polls every 50 ms, so the container is asked well before the limit.
    spec.idle_grace = Duration::from_millis(200);
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let token = FakeToken("sk-ant-oat01-FAKE".into());
    let runtime = StuckRuntime(stuck);
    let run = run_step(&db.pool, &runtime, &token, &ClaudeAgent, &req);
    let ended = tokio::time::timeout(FAR_PAST, run).await;
    let ended = ended.unwrap_or_else(|_| {
        panic!("the run was still going {FAR_PAST:?} into a limit of {LIMIT:?}")
    });
    // An error carries its own reason; an outcome must name one.
    if let Ok(o) = ended {
        assert_eq!(o.status, "failed");
        assert!(o.exit_reason.is_some(), "no reason");
    }
    let running: i64 =
        sqlx::query_scalar("select count(*) from step_runs where status = 'running'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(running, 0);
}

#[tokio::test]
async fn bug469_a_container_start_that_never_answers_ends_at_the_limit() {
    ends_with_a_reason(Stuck::Start).await;
}

#[tokio::test]
async fn bug469_a_container_check_that_never_answers_ends_at_the_limit() {
    ends_with_a_reason(Stuck::IsRunning).await;
}
