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
    /// Run one agent step by hand
    #[command(subcommand)]
    Step(StepCommand),
}

#[derive(Subcommand)]
enum StepCommand {
    /// Run a step in a container (exit 0 succeeded, 1 failed, 3 same input as an earlier run)
    Run(b42_runner::cli::StepRunArgs),
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
        }
        Command::Step(StepCommand::Run(args)) => {
            let code = b42_runner::cli::run(args).await?;
            if code != 0 {
                std::process::exit(code);
            }
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("b42: {e:#}");
        std::process::exit(1);
    }
}
