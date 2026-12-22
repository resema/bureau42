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
    /// The Inbox: items that need the owner
    Inbox(b42_inbox::cli::InboxArgs),
}

async fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
            Ok(0)
        }
        Command::Inbox(args) => b42_inbox::cli::run(args).await,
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
            std::process::exit(1);
        }
    }
}
