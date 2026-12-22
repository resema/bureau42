use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "b42", version, about = "bureau42 command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Apply database migrations
    Migrate,
    /// Repositories
    #[command(subcommand)]
    Repo(b42_queue::RepoCmd),
    /// Merge queue
    #[command(subcommand)]
    Queue(b42_queue::QueueCmd),
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
        }
        Command::Repo(c) => c.execute(&b42_store::connect_from_env().await?).await?,
        Command::Queue(c) => {
            let pool = b42_store::connect_from_env().await?;
            c.execute(&pool, &b42_queue::GhCli::default()).await?
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("b42: {e:#}");
        let code = e
            .downcast_ref::<b42_queue::ExitError>()
            .map_or(1, |x| x.code);
        std::process::exit(code);
    }
}
