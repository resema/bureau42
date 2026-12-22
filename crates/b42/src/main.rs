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
    /// The bug lane
    Bug {
        #[command(subcommand)]
        command: BugCommand,
    },
}

#[derive(Subcommand)]
enum BugCommand {
    /// List the recorded bugs
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show one bug
    Show { id: i64 },
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
        }
        Command::Bug { command } => {
            let pool = b42_store::connect_from_env().await?;
            match command {
                BugCommand::List { json } => {
                    let bugs = b42_bug::store::list(&pool).await?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&bugs)?);
                    } else {
                        for b in &bugs {
                            println!(
                                "{}\t{}#{}\t{}\t{}",
                                b.id, b.repo_name, b.issue_number, b.state, b.title
                            );
                        }
                    }
                }
                BugCommand::Show { id } => {
                    let bug = b42_bug::store::get(&pool, id)
                        .await?
                        .ok_or_else(|| anyhow::anyhow!("no bug {id}"))?;
                    print!("{}", b42_bug::store::render(&bug));
                }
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
