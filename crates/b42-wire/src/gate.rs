//! The scheduler's gate (#190, SYS-122): the step's CLI and model from the registry, then the
//! judgment the runner makes, recording no run.

use anyhow::Result;
use b42_agents::Registry;
use b42_bug::ports::Step;
use b42_feature::ports::StepGate;
use sqlx::PgPool;
use std::pin::Pin;

pub struct RegistryGate {}

impl RegistryGate {
    pub fn new(pool: PgPool, registry: Registry, window_pu: f64) -> RegistryGate {
        todo!()
    }
}

impl StepGate for RegistryGate {
    fn waits<'life0, 'async_trait>(
        &'life0 self,
        step: Step,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        todo!()
    }
}
