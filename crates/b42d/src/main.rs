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
    let mut last = String::new();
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
        tokio::time::sleep(PANES_EVERY).await;
    }
}

async fn run() -> anyhow::Result<()> {
    let pool = b42_store::connect_from_env().await?;
    b42_store::migrate(&pool).await?;
    println!("b42d ready");

    let notifier = Arc::new(b42_inbox::HerdrNotifier::from_env());
    let ports = b42_wire::live_ports(pool.clone(), notifier)?;
    let bugs =
        b42_wire::daemon::BugLoop::new(pool.clone(), b42_bug::Lane::new(pool.clone(), ports));

    let features = b42_wire::features::FeatureLoop::new(
        pool.clone(),
        b42_feature::FeatureLane::new(
            pool.clone(),
            b42_wire::live_feature_ports(
                pool.clone(),
                Arc::new(b42_inbox::HerdrNotifier::from_env()),
            )?,
        ),
    );

    let mut term = signal(SignalKind::terminate())?;
    let forge = b42_queue::GhCli::default();
    let opts = b42_queue::RunOpts::default();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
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
        // SYS-17 to SYS-20: Shape and T1; Design and later are not wired yet.
        _ = async {
            loop {
                if let Err(e) = features.pass().await {
                    eprintln!("b42d: feature loop: {e:#}");
                }
                tokio::time::sleep(FEATURE_EVERY).await;
            }
        } => {}
        // SYS-16: feature intake.
        _ = async {
            let hub = b42_wire::github::GitHub::default();
            loop {
                if let Err(e) = b42_feature::intake_all(&pool, &hub).await {
                    eprintln!("b42d: feature intake: {e:#}");
                }
                tokio::time::sleep(FEATURE_EVERY).await;
            }
        } => {}
        _ = pane_loop(pool.clone()) => {}
    }
    pool.close().await;
    Ok(())
}

#[tokio::main]
async fn main() {
    Cli::parse();
    if let Err(e) = run().await {
        eprintln!("b42d: {e:#}");
        std::process::exit(1);
    }
}
