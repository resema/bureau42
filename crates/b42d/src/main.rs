use clap::Parser;
use tokio::signal::unix::{SignalKind, signal};

#[derive(Parser)]
#[command(name = "b42d", version, about = "bureau42 daemon")]
struct Cli {}

async fn run() -> anyhow::Result<()> {
    let pool = b42_store::connect_from_env().await?;
    b42_store::migrate(&pool).await?;
    println!("b42d ready");

    let mut term = signal(SignalKind::terminate())?;
    let forge = b42_queue::GhCli::default();
    let opts = b42_queue::RunOpts::default();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
        _ = async {
            loop {
                b42_queue::run_all(&pool, &forge, &opts).await;
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        } => {}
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
