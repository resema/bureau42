//! Which agent runs a step: one [`AgentRunner`] per adapter the config names, picked per step
//! by the [`Registry`] (Q4 A: manual choice in `bureau42.toml`).

use crate::agent::{AgentRunner, spec_step};
use crate::gate::RegistryGate;
use anyhow::Result;
use async_trait::async_trait;
use b42_agents::Registry;
use b42_bug::ports as p;
use b42_runner::runtime::{DockerCli, Keychain};
use sqlx::PgPool;
use std::collections::BTreeMap;

pub struct RoutedRunner {
    registry: Registry,
    runners: BTreeMap<String, AgentRunner<DockerCli, Keychain>>,
    /// Says whether a bug put first could start its own step (F188).
    gate: RegistryGate,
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
            gate: RegistryGate::from_env(pool, registry.clone()),
        })
    }
}

#[async_trait]
impl p::StepRunner for RoutedRunner {
    async fn run(&self, req: &p::StepRequest) -> Result<p::StepResult> {
        let route = self.registry.route(spec_step(req.step).as_str());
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
