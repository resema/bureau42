mod feed;

use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

#[derive(Parser)]
#[command(name = "b42d", version, about = "bureau42 daemon")]
struct Cli {}

const BUG_EVERY: Duration = Duration::from_secs(30);
const FEATURE_EVERY: Duration = Duration::from_secs(30);
const PANES_EVERY: Duration = Duration::from_secs(5);
const MILESTONE_EVERY: Duration = Duration::from_secs(30);
/// `ASSUMPTION` (F149): 30 seconds.
const REQUIREMENTS_EVERY: Duration = Duration::from_secs(30);
const DECISION_EVERY: Duration = Duration::from_secs(30);
/// `ASSUMPTION`: 30 seconds.
const QUESTION_EVERY: Duration = Duration::from_secs(30);
const MONITOR_EVERY: Duration = Duration::from_secs(60);
const OFFER_EVERY: Duration = Duration::from_secs(60);
const USAGE_EVERY: Duration = Duration::from_secs(30);
const AUTO_EVERY: Duration = Duration::from_secs(10);

/// `b42` next to this binary, else the one on `PATH`.
fn b42_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("b42")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| "b42".into())
}

/// SYS-14: every running step has a pane in bureau42's herdr. Without that
/// herdr running, nothing happens.
async fn pane_loop(pool: sqlx::PgPool) {
    let Ok(herdr) = b42_herdr::Herdr::from_env() else {
        return std::future::pending().await;
    };
    let b42 = b42_path();
    let layout = b42_herdr::layout::Opts {
        b42: b42.clone(),
        repo: b42_herdr::layout::repo_dir(),
    };
    let mut last_ws = String::new();
    let mut last = String::new();
    let mut last_layout = String::new();
    loop {
        match b42_herdr::panes::sync(&herdr, &pool, &b42).await {
            Ok(_) => last.clear(),
            Err(e) => {
                let msg = format!("{e:#}");
                if msg != last {
                    eprintln!("b42d: panes: {msg}");
                    last = msg;
                }
            }
        }
        // U7: the board panes a herdr restart left as plain shells.
        let (h, l) = (herdr.clone(), layout.clone());
        match tokio::task::spawn_blocking(move || b42_herdr::layout::ensure(&h, &l)).await {
            Ok(Ok(_)) => last_layout.clear(),
            Ok(Err(e)) => {
                let msg = format!("{e:#}");
                if msg != last_layout {
                    eprintln!("b42d: board layout: {msg}");
                    last_layout = msg;
                }
            }
            Err(_) => {}
        }
        // G3 B4 (SYS-42): the workspace of every building feature, with its story runs.
        match b42_herdr::feature_ws::sync(&herdr, &pool, &b42).await {
            Ok(_) => last_ws.clear(),
            Err(e) => {
                let msg = format!("{e:#}");
                if msg != last_ws {
                    eprintln!("b42d: feature workspaces: {msg}");
                    last_ws = msg;
                }
            }
        }
        tokio::time::sleep(PANES_EVERY).await;
    }
}

/// U3: every pass writes the heartbeat and reports the sidebar tokens to
/// bureau42's herdr. A failing herdr call is logged once per kind and never
/// stops the loop; the heartbeat is written first, so a slow herdr cannot
/// make the daemon look stale.
async fn report_loop(pool: sqlx::PgPool) {
    use b42_herdr::tokens::{self, Failure, FailureLog};
    let herdr = b42_herdr::Herdr::from_env().ok();
    let mut log = FailureLog::default();
    let every = b42_store::heartbeat::seconds_from_env(
        "B42_HEARTBEAT_EVERY_S",
        b42_store::heartbeat::PASS_EVERY,
    );
    loop {
        let mut failures = vec![];
        let mut fail =
            |kind: &'static str, e: anyhow::Error| failures.push(Failure { kind, error: e });
        match b42_store::heartbeat::beat(&pool).await {
            Err(e) => fail("heartbeat", e),
            Ok(at) => {
                if let Some(h) = &herdr {
                    match tokens::load(&pool, &at).await {
                        Err(e) => fail("tokens read", e),
                        Ok(snap) => {
                            let h = h.clone();
                            match tokio::task::spawn_blocking(move || tokens::report(&h, &snap))
                                .await
                            {
                                Ok(f) => failures.extend(f),
                                Err(e) => fail("tokens report", e.into()),
                            }
                        }
                    }
                }
            }
        }
        for line in log.update(&failures) {
            eprintln!("{line}");
        }
        tokio::time::sleep(every).await;
    }
}

/// SYS-38: keep a current reading of the plan usage of every routed CLI that has a plan window,
/// for the guard and the cost pane: read it when the last one expired, and after a failure try
/// again a minute later.
async fn usage_loop(pool: sqlx::PgPool, agents: b42_agents::Registry) {
    use b42_runner::plan_usage::{Refresh, refresh, window_of};
    let mut read = agents.routed();
    read.retain(|agent| window_of(agent.as_ref()) == Some(agent.id().0));
    loop {
        for agent in &read {
            let id = agent.id().0;
            match refresh(&pool, agent.as_ref()).await {
                Ok(Refresh::Failed(why)) => {
                    eprintln!(
                        "b42d: cannot read the plan usage of {id}, no new run of it starts: {why}"
                    );
                }
                Ok(Refresh::Read | Refresh::NotDue) => {}
                Err(e) => eprintln!("b42d: plan usage of {id}: {e:#}"),
            }
        }
        tokio::time::sleep(USAGE_EVERY).await;
    }
}

/// F179: the pass of auto mode. It does nothing while auto mode is off.
async fn auto_loop(pool: sqlx::PgPool, agents: b42_agents::Registry) {
    use b42_wire::auto::{DecidingRun, LiveGitHub, ReleasedBuild, pass};
    let run = match DecidingRun::from_env(pool.clone(), &agents) {
        Ok(run) => run,
        Err(e) => return eprintln!("b42d: auto mode cannot run: {e:#}"),
    };
    let github = LiveGitHub {
        pool,
        gh: b42_wire::gh::Gh::default(),
        self_repo: run.self_repo.clone(),
    };
    loop {
        if let Err(e) = pass(&run, &github, &ReleasedBuild).await {
            eprintln!("b42d: auto mode: {e:#}");
        }
        tokio::time::sleep(AUTO_EVERY).await;
    }
}

/// SYS-65: one daemon per `B42_HOME`. The lock ends with the process.
fn lock_home() -> anyhow::Result<std::fs::File> {
    let home = b42_herdr::home_dir();
    std::fs::create_dir_all(&home)?;
    let file = std::fs::File::create(home.join("daemon.lock"))?;
    file.try_lock()
        .map_err(|e| anyhow::anyhow!("another b42d runs for {}: {e}", home.display()))?;
    Ok(file)
}

/// Returns when the supervisor that started this daemon is gone, so that none is left behind.
async fn orphaned() {
    let Some(supervisor) = std::env::var("B42_SUPERVISED")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
    else {
        return std::future::pending().await;
    };
    while std::os::unix::process::parent_id() == supervisor {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    eprintln!("b42d: the supervisor is gone, stopping");
}

/// SYS-66: offer a green `main` of bureau42's own repository (`B42_SELF_REPO`, else `self_repo`
/// under `[deploy]`) for deploy. Both are read once, at the start of the daemon.
async fn offer_loop(pool: sqlx::PgPool) {
    let file = b42_store::settings::deploy().unwrap_or_else(|e| {
        eprintln!("b42d: {e:#}");
        Default::default()
    });
    let repo = file.with_env(|k| std::env::var(k).ok()).self_repo;
    let (Some(repo), Some(running)) = (repo, b42_store::heartbeat::running_sha()) else {
        return std::future::pending().await;
    };
    let hub = b42_wire::github::GitHub::default();
    let notifier = b42_inbox::HerdrNotifier::from_env();
    let b42 = b42_path();
    let start = |sha: &str| -> anyhow::Result<()> {
        let ok = std::process::Command::new(&b42)
            .args(["deploy", sha, "--detach"])
            .status()?
            .success();
        anyhow::ensure!(ok, "b42 deploy did not start");
        Ok(())
    };
    let offers = b42_wire::deploy::Offers {
        pool: &pool,
        host: &hub,
        notifier: &notifier,
        repo: &repo,
        running,
        start: &start,
    };
    loop {
        if let Err(e) = offers.pass().await {
            eprintln!("b42d: deploy offer: {e:#}");
        }
        tokio::time::sleep(OFFER_EVERY).await;
    }
}

/// #386: a step routed to a CLI the budget can never price would hold its work for ever. The
/// daemon does not start with one.
fn check_prices(agents: &b42_agents::Registry) -> anyhow::Result<()> {
    let mut unpriced = Vec::new();
    for (step, agent, model) in agents.billed_steps() {
        if let Err(why) = b42_store::budget::price(agent, model.as_deref())? {
            unpriced.push(format!(
                "[agent.steps.{}]: {why}. Set model and [{agent}_price.\"<model>\"]",
                step.as_str()
            ));
        }
    }
    anyhow::ensure!(
        unpriced.is_empty(),
        "the config file routes steps without a price:\n{}",
        unpriced.join("\n")
    );
    Ok(())
}

async fn run() -> anyhow::Result<()> {
    let _lock = lock_home()?;
    // Which agent CLI runs which step: `[agent]` of $B42_CONFIG, Claude when absent.
    let agents = b42_agents::Registry::from_env()?;
    check_prices(&agents)?;
    let pool = b42_store::connect_from_env().await?;
    b42_store::migrate(&pool).await?;
    // Runs still `running` belonged to an earlier daemon: they are gone (SYS-29's 10 minute rule
    // then closes their panes).
    match b42_runner::lost::mark_lost_runs(&pool, &b42_runner::DockerCli).await {
        Ok(ids) if !ids.is_empty() => eprintln!("b42d: lost runs marked failed: {ids:?}"),
        Ok(_) => {}
        Err(e) => eprintln!("b42d: cannot mark lost runs: {e:#}"),
    }
    println!("b42d ready");

    let notifier = Arc::new(b42_inbox::HerdrNotifier::from_env());
    let ports = b42_wire::live_ports(pool.clone(), notifier, &agents)?;
    let bugs =
        b42_wire::daemon::BugLoop::new(pool.clone(), b42_bug::Lane::new(pool.clone(), ports));

    let features = b42_wire::features::FeatureLoop::new(
        pool.clone(),
        b42_feature::FeatureLane::new(
            pool.clone(),
            b42_wire::live_feature_ports(
                pool.clone(),
                Arc::new(b42_inbox::HerdrNotifier::from_env()),
                &agents,
            )?,
        ),
    )
    // #190: the story scheduler asks per step, by the CLI the step is routed to.
    .with_gate(Arc::new(b42_wire::routing::HoldGate::from_env(
        pool.clone(),
        agents.clone(),
    )));

    let mut term = signal(SignalKind::terminate())?;
    let forge = b42_queue::GhCli {
        notify: Some(Arc::new(b42_inbox::HerdrNotifier::from_env())),
        ..Default::default()
    };
    let opts = b42_queue::RunOpts::default();
    // A task of its own: a deciding run takes long, and the others must go on beside it.
    let auto = tokio::spawn(auto_loop(pool.clone(), agents.clone()));
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
        _ = orphaned() => {}
        _ = offer_loop(pool.clone()) => {}
        // The queue loop: S2's, on its own.
        _ = async {
            loop {
                b42_queue::run_all(&pool, &forge, &opts).await;
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        } => {}
        // The bug loop only starts lane tasks and never waits for them.
        _ = async {
            loop {
                if let Err(e) = bugs.pass().await {
                    eprintln!("b42d: bug loop: {e:#}");
                }
                tokio::time::sleep(BUG_EVERY).await;
            }
        } => {}
        // SYS-17 to SYS-24: Shape, T1, Design, Cut, T2 and the plan load.
        _ = async {
            loop {
                if let Err(e) = features.pass().await {
                    eprintln!("b42d: feature loop: {e:#}");
                }
                tokio::time::sleep(FEATURE_EVERY).await;
            }
        } => {}
        // SYS-52: the milestone pass closes and reopens milestones.
        _ = async {
            loop {
                match features.milestones_pass().await {
                    Ok(changes) => {
                        for (id, c) in changes {
                            eprintln!("b42d: milestone {id}: {c:?}");
                        }
                    }
                    Err(e) => eprintln!("b42d: milestone pass: {e:#}"),
                }
                tokio::time::sleep(MILESTONE_EVERY).await;
            }
        } => {}
        // F149: the requirements of every repository into Postgres.
        _ = async {
            loop {
                if let Err(e) = features.requirements_pass().await {
                    eprintln!("b42d: requirements pass: {e:#}");
                }
                tokio::time::sleep(REQUIREMENTS_EVERY).await;
            }
        } => {}
        // SYS-53, SYS-54: the monitor watches the default branches.
        _ = async {
            let hub = Arc::new(b42_wire::github::GitHub::default().telling(
                pool.clone(),
                Arc::new(b42_inbox::HerdrNotifier::from_env()),
            ));
            let monitor = b42_feature::monitor::Monitor::new(pool.clone(), hub.clone(), hub.clone(), hub);
            loop {
                match b42_wire::features::monitor_pass(&pool, &monitor).await {
                    Ok(lines) => {
                        for line in lines {
                            eprintln!("b42d: monitor: {line}");
                        }
                    }
                    Err(e) => eprintln!("b42d: monitor: {e:#}"),
                }
                tokio::time::sleep(MONITOR_EVERY).await;
            }
        } => {}
        // SYS-16: feature intake.
        _ = async {
            let hub = b42_wire::github::GitHub::default().telling(
                pool.clone(),
                Arc::new(b42_inbox::HerdrNotifier::from_env()),
            );
            loop {
                if let Err(e) = b42_feature::intake_all(&pool, &hub).await {
                    eprintln!("b42d: feature intake: {e:#}");
                }
                tokio::time::sleep(FEATURE_EVERY).await;
            }
        } => {}
        // U10: the open questions of decision PRs as inbox items.
        _ = async {
            let sync = b42_wire::decisions::DecisionSync::new(
                pool.clone(),
                b42_wire::gh::Gh::default(),
                Arc::new(b42_inbox::HerdrNotifier::from_env()),
            );
            loop {
                for e in sync.pass().await {
                    eprintln!("b42d: decisions: {e}");
                }
                tokio::time::sleep(DECISION_EVERY).await;
            }
        } => {}
        // arc42 06 "Work that is dropped": its open questions are cleared.
        _ = async {
            let hub = b42_wire::github::GitHub::default();
            loop {
                if let Err(e) = b42_wire::question::withdraw(&pool, &hub).await {
                    eprintln!("b42d: question withdrawal: {e:#}");
                }
                tokio::time::sleep(QUESTION_EVERY).await;
            }
        } => {}
        // The daemon pane: the `now` line and the log in plain words.
        _ = feed::run(pool.clone()) => {}
        _ = pane_loop(pool.clone()) => {}
        // U3: heartbeat and sidebar tokens.
        _ = report_loop(pool.clone()) => {}
        _ = usage_loop(pool.clone(), agents.clone()) => {}
    }
    auto.abort();
    pool.close().await;
    Ok(())
}

#[tokio::main]
async fn main() {
    b42_store::settings::enable();
    b42_store::set_application_name("b42d");
    Cli::parse();
    if let Err(e) = run().await {
        eprintln!("b42d: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_agents::{AgentTable, Registry};

    #[test]
    fn prices_follow_the_billed_agent_and_skip_subscription_steps() {
        let config =
            "[agent.steps.test]\nagent='codex'\n[agent.login.codex]\nauth='plan'\nruns=3\nhours=5";
        let registry = |s: &str| Registry::from_table(AgentTable::parse(s).unwrap()).unwrap();
        check_prices(&registry(config)).unwrap();
        let with_kimi = format!("{config}\n[agent.steps.build]\nagent='kimi'\nmodel='kimi-k3'");
        let reason = check_prices(&registry(&with_kimi)).unwrap_err().to_string();
        assert!(
            reason.contains("kimi_price") && reason.contains("agent.steps.build"),
            "{reason}"
        );
        assert!(
            !reason.contains("codex_price") && !reason.contains("agent.steps.test"),
            "{reason}"
        );
    }
}
