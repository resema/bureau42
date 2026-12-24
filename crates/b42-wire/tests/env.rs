//! Budget and timeout come from the environment. Its own test binary: it sets variables.

use b42_agent_claude::ClaudeAgent;
use b42_wire::agent::AgentRunner;
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn budget_and_timeout_default_and_come_from_the_environment() {
    let pool = sqlx::PgPool::connect_lazy("postgres://x@localhost/x").unwrap();
    // SAFETY: the only test of this binary, so no other thread reads the environment.
    unsafe {
        std::env::remove_var("B42_STEP_BUDGET_TOKENS");
        std::env::remove_var("B42_STEP_TIMEOUT_S");
    }
    let r = AgentRunner::from_env(pool.clone(), Arc::new(ClaudeAgent)).unwrap();
    assert_eq!(r.budget_tokens, 5_000_000);
    assert_eq!(r.timeout, Duration::from_secs(1200));
    unsafe {
        std::env::set_var("B42_STEP_BUDGET_TOKENS", "123");
        std::env::set_var("B42_STEP_TIMEOUT_S", "7");
    }
    let r = AgentRunner::from_env(pool.clone(), Arc::new(ClaudeAgent)).unwrap();
    assert_eq!(r.budget_tokens, 123);
    assert_eq!(r.timeout, Duration::from_secs(7));
    unsafe { std::env::set_var("B42_STEP_BUDGET_TOKENS", "lots") };
    assert!(AgentRunner::from_env(pool, Arc::new(ClaudeAgent)).is_err());
}
