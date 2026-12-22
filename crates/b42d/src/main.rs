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
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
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
