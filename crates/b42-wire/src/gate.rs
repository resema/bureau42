//! The scheduler's gate (#190, SYS-122): the step's CLI and model from the registry, then the
//! judgment the runner makes, recording no run.

use crate::agent::spec_step;
use anyhow::Result;
use async_trait::async_trait;
use b42_agents::Registry;
use b42_bug::ports::Step;
use b42_feature::ports::StepGate;
use b42_runner::RunnerError;
use b42_store::agent_choice::{self, Target};
use b42_store::{budget, usage};
use sqlx::PgPool;

pub struct RegistryGate {
    pool: PgPool,
    registry: Registry,
    window_pu: f64,
}

impl RegistryGate {
    pub fn new(pool: PgPool, registry: Registry, window_pu: f64) -> RegistryGate {
        RegistryGate {
            pool,
            registry,
            window_pu,
        }
    }

    /// [`RegistryGate::new`] with the plan window size of the environment. A bad value is
    /// logged and gives the default here; the runner refuses every run with it.
    pub fn from_env(pool: PgPool, registry: Registry) -> RegistryGate {
        let window_pu = usage::window_pu_from_env().unwrap_or_else(|e| {
            eprintln!("b42d: {e:#}; using the default plan window");
            usage::DEFAULT_WINDOW_PU
        });
        RegistryGate::new(pool, registry, window_pu)
    }
}

#[async_trait]
impl StepGate for RegistryGate {
    /// Reads no plan usage: the recorded reading decides.
    async fn waits(&self, step: Step) -> Result<Option<String>> {
        self.judge(step, None).await
    }

    /// F407: the limit of the chosen agent; the run waits on it, never another CLI.
    async fn waits_of(&self, step: Step, of: Target) -> Result<Option<String>> {
        let chosen = agent_choice::chosen(&self.pool, &of).await?;
        self.judge(step, chosen.as_deref()).await
    }
}

impl RegistryGate {
    async fn judge(&self, step: Step, chosen: Option<&str>) -> Result<Option<String>> {
        let step = spec_step(step).as_str();
        let route = self.registry.route_for(step, chosen);
        // Never committed: the judgment's lock ends with it and nothing is recorded.
        let mut tx = self.pool.begin().await?;
        let why = if let Some(limit) = route.agent.run_window() {
            usage::judge_runs(&mut tx, route.agent.id().0, limit).await?
        } else if route.agent.capabilities().billed_per_token {
            let model = route.model.as_deref().filter(|m| !m.is_empty());
            match budget::judge_billed(&mut tx, route.agent.id().0, step, model).await? {
                budget::Judgment::Start { .. } => None,
                budget::Judgment::Wait(why) => Some(RunnerError::Budget(why).to_string()),
            }
        } else {
            let guard = usage::guard(&mut tx, self.window_pu, step).await?;
            guard
                .held()
                .then(|| b42_runner::runner::refused(guard).to_string())
        };
        tx.rollback().await?;
        Ok(why)
    }
}
