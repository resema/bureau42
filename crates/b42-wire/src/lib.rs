//! Real adapters for the five ports of the bug lane (G1.S4b): GitHub
//! through `gh api` and `git`, the agent runner, the merge queue and the
//! Inbox; and the daemon's bug loop.

mod adoption;
pub mod agent;
pub mod auto;
pub mod daemon;
pub mod decisions;
pub mod deploy;
pub mod excerpt;
pub mod features;
pub mod gate;
pub mod gh;
pub mod github;
pub mod inbox;
pub mod question;
pub mod queue;
pub mod revert;
pub mod routing;

use b42_agents::Registry;
use b42_bug::Ports;
use b42_inbox::Notifier;
use sqlx::PgPool;
use std::sync::Arc;

/// The ports of the daemon: GitHub, the Docker agent runner, the queue
/// table and the Inbox with its toast.
pub fn live_ports(
    pool: PgPool,
    notifier: Arc<dyn Notifier>,
    agents: &Registry,
) -> anyhow::Result<Ports> {
    let hub = Arc::new(github::GitHub::default().telling(pool.clone(), notifier.clone()));
    Ok(Ports {
        forge: hub.clone(),
        code: hub,
        runner: Arc::new(routing::RoutedRunner::from_env(pool.clone(), agents)?),
        queue: Arc::new(queue::DbQueue::new(pool.clone())),
        inbox: Arc::new(inbox::DbInbox::new(pool, notifier)),
    })
}

/// The ports of the feature lane: the same GitHub, runner and Inbox.
pub fn live_feature_ports(
    pool: PgPool,
    notifier: Arc<dyn Notifier>,
    agents: &Registry,
) -> anyhow::Result<b42_feature::Ports> {
    let hub = Arc::new(github::GitHub::default().telling(pool.clone(), notifier.clone()));
    Ok(b42_feature::Ports {
        forge: hub.clone(),
        code: hub.clone(),
        runner: Arc::new(routing::RoutedRunner::from_env(pool.clone(), agents)?),
        inbox: Arc::new(inbox::DbInbox::new(pool.clone(), notifier)),
        host: hub,
        queue: Arc::new(queue::DbQueue::new(pool)),
    })
}
