use b42::forge::GhCli;
use b42::git::Remote;
use b42::{Refused, demo};
use clap::{Args, Parser, Subcommand};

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
    /// The bug lane
    Bug {
        #[command(subcommand)]
        command: BugCommand,
    },
    /// Reset or seed the demo repository on GitHub (needs `gh` logged in)
    Demo {
        #[command(subcommand)]
        command: DemoCommand,
    },
}

#[derive(Args)]
struct Target {
    /// The demo repository, `owner/name`
    #[arg(long)]
    repo: String,
    /// Confirm that this acts on the real repository
    #[arg(long)]
    yes: bool,
}

#[derive(Subcommand)]
enum DemoCommand {
    /// Force main back to the `baseline` tag, close PRs and bug issues, delete
    /// other branches, clear the repo's live state
    Reset(Target),
    /// Introduce seeded bug N on the baseline and open its issue
    Seed {
        /// Seed number, 1 to 3
        n: u32,
        #[command(flatten)]
        target: Target,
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
            Ok(0)
        }
        Command::Demo {
            command: DemoCommand::Reset(t),
        } => {
            let remote = Remote::new(demo::remote_url(&t.repo));
            // Connect first: fail before anything on GitHub is changed.
            let pool = if t.yes {
                Some(b42_store::connect_from_env().await?)
            } else {
                None
            };
            let line = match &pool {
                Some(pool) => demo::reset(&remote, &GhCli, pool, &t.repo, t.yes).await?,
                None => return b42::refuse("reset destroys history; pass --yes"),
            };
            println!("{line}");
            Ok(0)
        }
        Command::Demo {
            command: DemoCommand::Seed { n, target: t },
        } => {
            let remote = Remote::new(demo::remote_url(&t.repo));
            println!("{}", demo::seed(&remote, &GhCli, &t.repo, n, t.yes)?);
            Ok(0)
        }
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
            let code = if e.downcast_ref::<Refused>().is_some() {
                2
            } else {
                e.downcast_ref::<b42_queue::ExitError>()
                    .map_or(1, |x| x.code)
            };
            std::process::exit(code);
        }
    }
}
