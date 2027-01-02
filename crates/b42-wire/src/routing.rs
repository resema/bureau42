//! Which agent runs a step: one [`AgentRunner`] per adapter, picked per run by the
//! [`Registry`]: the agent chosen for the feature, story or bug (F407, ADR-0078), else the one
//! the host's config gives the step (Q4 A).

use crate::agent::{AgentRunner, spec_step};
use anyhow::Result;
use async_trait::async_trait;
use b42_agents::Registry;
use b42_bug::ports as p;
use b42_feature::ports::StepGate;
use b42_runner::RunnerError;
use b42_runner::plan_usage::window_of;
use b42_runner::runner::refused;
use b42_runner::runtime::{DockerCli, Keychain};
use b42_store::agent_choice::{self, Target};
use b42_store::{budget, usage};
use sqlx::PgPool;
use std::collections::BTreeMap;

/// The daemon's gate: the routed agent's own limit, window or budget (F230), judged as the
/// runner judges it, recording no run.
pub struct HoldGate {
    registry: Registry,
    window_pu: f64,
    pool: PgPool,
}

impl HoldGate {
    /// With the plan window size of the environment; a bad value gives the default here, the
    /// runner refuses every run with it.
    pub fn from_env(pool: PgPool, registry: Registry) -> HoldGate {
        HoldGate {
            registry,
            window_pu: usage::window_pu_from_env().unwrap_or(usage::DEFAULT_WINDOW_PU),
            pool,
        }
    }

    /// Records no run and reads no plan usage.
    async fn judge(&self, step: p::Step, chosen: Option<&str>) -> Result<Option<String>> {
        let name = spec_step(step).as_str();
        let route = self.registry.route_for(name, chosen);
        let agent = route.agent;
        let id = agent.id().0;
        if let Some(of) = window_of(agent.as_ref()) {
            // Dropped uncommitted: the judgment's lock ends with it.
            let mut tx = self.pool.begin().await?;
            let guard = usage::guard_for(&mut tx, of, self.window_pu, name).await?;
            if guard.held() {
                return Ok(Some(refused(guard).to_string()));
            }
        }
        if let Some(hold) = usage::limit_hold_for(&self.pool, id).await? {
            return Ok(Some(RunnerError::UsageLimit(hold).to_string()));
        }
        // A run count or a budget; a CLI with neither is not held. Dropped uncommitted too.
        let mut tx = self.pool.begin().await?;
        if let Some(limit) = agent.run_window() {
            return usage::judge_runs(&mut tx, id, limit).await;
        }
        if !agent.capabilities().billed_per_token {
            return Ok(None);
        }
        let model = route.model.as_deref().filter(|m| !m.is_empty());
        Ok(
            match budget::judge_billed(&mut tx, id, name, model).await? {
                budget::Judgment::Start { .. } => None,
                budget::Judgment::Wait(why) => Some(RunnerError::Budget(why).to_string()),
            },
        )
    }
}

#[async_trait]
impl StepGate for HoldGate {
    async fn waits(&self, step: p::Step) -> Result<Option<String>> {
        self.judge(step, None).await
    }

    async fn waits_of(&self, step: p::Step, of: Target) -> Result<Option<String>> {
        let chosen = agent_choice::chosen(&self.pool, &of).await?;
        self.judge(step, chosen.as_deref()).await
    }
}

pub struct RoutedRunner {
    registry: Registry,
    runners: BTreeMap<String, AgentRunner<DockerCli, Keychain>>,
    /// Says whether a bug put first could start its own step (F188).
    gate: HoldGate,
    pool: PgPool,
}

impl RoutedRunner {
    /// Docker and one Keychain item per adapter; the Keychain is only read when a step of that
    /// adapter starts.
    pub fn from_env(pool: PgPool, registry: &Registry) -> Result<Self> {
        let mut runners = BTreeMap::new();
        for (name, agent) in registry.agents() {
            runners.insert(
                name.to_owned(),
                AgentRunner::from_env(pool.clone(), agent.clone())?,
            );
        }
        Ok(RoutedRunner {
            registry: registry.clone(),
            runners,
            gate: HoldGate::from_env(pool.clone(), registry.clone()),
            pool,
        })
    }
}

/// What the run of `req` belongs to: Reproduce and Fix are a bug's, every other step is a
/// feature's, whose id `bug_id` then is (as the runner reads it).
fn target(req: &p::StepRequest) -> Target {
    match (req.step, &req.story_id) {
        (p::Step::Reproduce | p::Step::Fix, _) => Target::Bug(req.bug_id),
        (_, Some(story)) => Target::Story(req.bug_id, story.clone()),
        (_, None) => Target::Feature(req.bug_id),
    }
}

#[async_trait]
impl p::StepRunner for RoutedRunner {
    async fn run(&self, req: &p::StepRequest) -> Result<p::StepResult> {
        let chosen = agent_choice::chosen(&self.pool, &target(req)).await?;
        let route = self
            .registry
            .route_for(spec_step(req.step).as_str(), chosen.as_deref());
        let runner = &self.runners[route.agent.id().0];
        runner
            .execute_gated(
                req,
                route.model.as_deref(),
                route.effort.as_deref(),
                &self.gate,
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f407_reproduce_and_fix_are_a_bugs_every_other_step_a_features() {
        let req = |step, story: Option<&str>| p::StepRequest {
            repo: p::RepoRef {
                id: 1,
                name: "r".into(),
                github: "o/r".into(),
                default_branch: "main".into(),
            },
            step,
            bug_id: 3,
            story_id: story.map(str::to_owned),
            prompt: String::new(),
            context_pack: vec![],
            base_branch: "main".into(),
            merge_branch: None,
            handoff: None,
        };
        assert_eq!(target(&req(p::Step::Fix, None)), Target::Bug(3));
        assert_eq!(target(&req(p::Step::Reproduce, None)), Target::Bug(3));
        assert_eq!(target(&req(p::Step::Shape, None)), Target::Feature(3));
        assert_eq!(
            target(&req(p::Step::Build, Some("a"))),
            Target::Story(3, "a".into())
        );
    }
}
