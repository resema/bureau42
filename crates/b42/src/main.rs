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

async fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Migrate => {
            let pool = b42_store::connect_from_env().await?;
            b42_store::migrate(&pool).await?;
            println!("migrated");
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
        }
        Command::Demo {
            command: DemoCommand::Seed { n, target: t },
        } => {
            let remote = Remote::new(demo::remote_url(&t.repo));
            println!("{}", demo::seed(&remote, &GhCli, &t.repo, n, t.yes)?);
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("b42: {e:#}");
        let code = if e.downcast_ref::<Refused>().is_some() {
            2
        } else {
            1
        };
        std::process::exit(code);
    }
}
