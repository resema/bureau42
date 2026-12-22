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
    /// The Inbox: items that need the owner
    Inbox(b42_inbox::cli::InboxArgs),
    /// Run one agent step by hand
    #[command(subcommand)]
    Step(StepCommand),
}

#[derive(Subcommand)]
enum StepCommand {
    /// Run a step in a container (exit 0 succeeded, 1 failed, 3 same input as an earlier run)
    Run(b42_runner::cli::StepRunArgs),
}

async fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
            Ok(0)
        }
        Command::Repo(c) => {
            c.execute(&b42_store::connect_from_env().await?).await?;
            Ok(0)
        }
        Command::Queue(c) => {
            let pool = b42_store::connect_from_env().await?;
            c.execute(&pool, &b42_queue::GhCli::default()).await?;
            Ok(0)
        }
        Command::Inbox(args) => b42_inbox::cli::run(args).await,
        Command::Step(StepCommand::Run(args)) => b42_runner::cli::run(args).await,
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(0) => {}
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("b42: {e:#}");
            let code = e
                .downcast_ref::<b42_queue::ExitError>()
                .map_or(1, |x| x.code);
            std::process::exit(code);
        }
    }
}
