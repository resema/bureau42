use b42::forge::GhCli;
use b42::git::Remote;
use b42::{Refused, demo};
use b42_board::link::{HerdrLink, Role};
use b42_feature::names;
use b42_store::agent_choice::Target as AgentTarget;
use clap::{Args, Parser, Subcommand};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Parser)]
#[command(name = "b42", version, about = "bureau42 command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Apply database migrations
    Migrate {
        /// Another database of the same server (`b42 deploy` tries migrations on a copy)
        #[arg(long)]
        database: Option<String>,
    },
    /// Build a commit of bureau42's own repository, back up, switch to it, roll back if unhealthy
    Deploy(b42::deploy::DeployArgs),
    /// Install a built release by hand: stop, back up, switch, roll back if unhealthy
    Install(b42::install::InstallArgs),
    /// Run the daemon and restart it after a crash (what the daemon pane runs)
    Supervise,
    /// Pause bureau42
    Pause {
        /// Why; replaces the note of an open pause
        #[arg(long)]
        note: Option<String>,
    },
    /// End the pause
    Resume,
    /// Auto mode: bureau42 decides while the owner is away, and the owner reviews
    #[command(subcommand)]
    Auto(b42::auto::AutoCommand),
    /// Repositories
    #[command(subcommand)]
    Repo(b42_queue::RepoCmd),
    /// Merge queue
    #[command(subcommand)]
    Queue(b42_queue::QueueCmd),
    /// The bureau42 panel: needs you, running, shipped today (reads Postgres)
    Board {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
    },
    /// The steps panel: both lanes with their steps, counts and items (reads Postgres)
    Steps {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
    },
    /// The PRs pane: every open pull request bureau42 made, and the brief of the selected one (reads Postgres)
    Prs {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
    },
    /// The cost pane: totals, plan window, today by kind, and the step runs with their cost (reads Postgres)
    Cost {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
        /// Print one line for the runs tab and exit
        #[arg(long)]
        line: bool,
        /// With --line: print it again every 30 s (for a pane of the runs tab)
        #[arg(long, requires = "line")]
        watch: bool,
    },
    /// The DB pane: the database, what to watch, the tables (reads Postgres, read only)
    Db {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
        #[command(subcommand)]
        command: Option<DbCommand>,
    },
    /// The roadmap pane: a row per milestone, the columns done, now, next and later (reads
    /// Postgres; stores only the selection)
    Plan {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
    },
    /// The pane of the feature selected on the roadmap
    PlanSelected {
        /// Show fake data, no database
        #[arg(long)]
        demo: bool,
    },
    /// One status line for herdr's tab bar; never fails
    Status {
        /// Print the single line (the only form so far)
        #[arg(long)]
        line: bool,
    },
    /// What is stuck and since when (reads Postgres once; exit 1 if anything is, or unreadable)
    Stuck,
    /// The Inbox: items that need the owner
    Inbox(b42_inbox::cli::InboxArgs),
    /// Run one agent step by hand
    #[command(subcommand)]
    Step(StepCommand),
    /// Start bureau42's own herdr, with the daemon in it
    Up {
        /// Open it in this terminal afterwards
        #[arg(long)]
        attach: bool,
    },
    /// Stop bureau42's own herdr (the daemon in it stops too)
    Down,
    /// Take on an issue someone else wrote, with its title and body as they are now
    Adopt {
        /// The issue's number
        issue: i32,
        /// The repository `owner/name`; default: the only registered repository
        #[arg(long)]
        repo: Option<String>,
    },
    /// The bug lane
    Bug {
        #[command(subcommand)]
        command: BugCommand,
    },
    /// Features: `b42 feature "<text>"` opens a feature issue, `b42 feature list` lists them, `earlier`/`later`/`park`/`release` plan one, `b42 feature <n>` shows one (steps, stories, DAG)
    #[command(args_conflicts_with_subcommands = true)]
    Feature(FeatureArgs),
    /// Milestones: `b42 milestone new "<name>" "<demo>"`, `add`/`move` a feature to a milestone, `remove` it, `rename`, `list`, `report <n>`
    Milestone {
        #[command(subcommand)]
        command: MilestoneCommand,
    },
    /// The monitor: one status line per repository (CI of the default branch, bugs it opened)
    Monitor {
        /// Make the daily run due now; the daemon starts it on its next pass
        #[arg(long)]
        now: bool,
    },
    /// Reset or seed the demo repository on GitHub (needs `gh` logged in)
    Demo {
        #[command(subcommand)]
        command: DemoCommand,
    },
}

#[derive(Subcommand)]
enum DbCommand {
    /// Give the database a new random password, kept in the Keychain
    RotatePassword,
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
    /// Force main back to the `baseline` tag, close PRs and bug and feature
    /// issues, delete other branches, clear the repo's live state
    Reset(Target),
    /// Introduce seeded bug N on the baseline and open its issue
    Seed {
        /// Seed number, 1 to 3
        n: u32,
        #[command(flatten)]
        target: Target,
    },
    /// File prepared feature idea N as an issue labelled `feature`
    SeedFeature {
        /// Idea number, 1 to 5
        n: u32,
        /// The demo repository `owner/name`; default: the only registered repository
        #[arg(long)]
        repo: Option<String>,
    },
    /// File ideas 2 and 3 as features of one new milestone (the G4 bar run)
    SeedMilestone {
        /// The demo repository `owner/name`; default: the only registered repository
        #[arg(long)]
        repo: Option<String>,
    },
    /// Push the seeded break of the G4 bar run to main
    Break(Target),
}

#[derive(Args)]
struct FeatureArgs {
    #[command(subcommand)]
    command: Option<FeatureCommand>,
    /// The idea, in a sentence or more; the first line becomes the issue title
    text: Option<String>,
    /// The repository `owner/name`; default: the only registered repository (with `<n>`: the
    /// repository, if several have a feature <n>)
    #[arg(long)]
    repo: Option<String>,
    /// With `<text>`: record the feature at once and put it into this milestone (`1` or `M1`)
    #[arg(long, value_parser = names::parse_milestone)]
    milestone: Option<i64>,
    /// With `<n>`: show the spec of the stories being built, not the rail
    #[arg(long)]
    spec: bool,
    /// With `<n>`: show fake data, no database
    #[arg(long)]
    demo: bool,
    /// With `<text>`: record the feature at once and run it on this agent CLI (F407)
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(b42_agents::AGENTS))]
    agent: Option<String>,
}

#[derive(Subcommand)]
enum FeatureCommand {
    /// The G3 Demo bar for one feature, measured from Postgres (reads only)
    Report {
        /// The feature's issue number (`54` or `F54`)
        #[arg(value_parser = names::parse_feature)]
        issue: i32,
    },
    /// List the recorded features: done, now, next in your order, later, dropped
    List {
        #[arg(long)]
        json: bool,
    },
    /// Swap a feature with the one before it in `next`
    Earlier(FeatureRef),
    /// Swap a feature with the one after it in `next`
    Later(FeatureRef),
    /// Take a feature of `next` back to `later`
    Park(FeatureRef),
    /// Put a feature of `later` at the end of `next`
    Release {
        #[command(flatten)]
        feature: FeatureRef,
        /// Run it on this agent CLI (F407)
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(b42_agents::AGENTS))]
        agent: Option<String>,
    },
    /// Choose the agent CLI of a feature (`54`) or a story (`54.2`); `none` clears (F407)
    Agent {
        /// `54`, `F54`, `54.2` or `F54.2`
        #[arg(value_parser = b42::agent_choice::parse_work)]
        work: (i32, Option<i32>),
        #[arg(value_parser = agent_words())]
        agent: String,
        /// The repository `owner/name` or its name, if several have a feature <n>
        #[arg(long)]
        repo: Option<String>,
    },
}

/// The CLIs and `none`.
fn agent_words() -> clap::builder::PossibleValuesParser {
    let words: Vec<&str> = b42_agents::AGENTS
        .into_iter()
        .chain([b42::agent_choice::NONE])
        .collect();
    clap::builder::PossibleValuesParser::new(words)
}

/// One recorded feature, as the commands that change it name it.
#[derive(Args)]
struct FeatureRef {
    /// The feature's issue number (`54` or `F54`)
    #[arg(value_parser = names::parse_feature)]
    issue: i32,
    /// The repository `owner/name` or its name, if several have a feature <issue>
    #[arg(long)]
    repo: Option<String>,
}

#[derive(Clone)]
enum Plan {
    Earlier,
    Later,
    Park,
    /// With the agent to run the feature on, if one was given.
    Release(Option<String>),
}

#[derive(Subcommand)]
enum MilestoneCommand {
    /// Create an open milestone: a name and one sentence of what is true when it is reached
    New { name: String, demo: String },
    /// Put a feature without a milestone into a milestone
    Add {
        /// The milestone's number (`1` or `M1`, see `b42 milestone list`)
        #[arg(value_parser = names::parse_milestone)]
        milestone: i64,
        /// The feature's issue number (`54` or `F54`)
        #[arg(value_parser = names::parse_feature)]
        issue: i32,
        /// The repository `owner/name` or its name, if several have a feature <issue>
        #[arg(long)]
        repo: Option<String>,
    },
    /// Move a feature from its milestone to another milestone
    Move {
        /// The milestone's number (`1` or `M1`)
        #[arg(value_parser = names::parse_milestone)]
        milestone: i64,
        /// The feature's issue number (`54` or `F54`)
        #[arg(value_parser = names::parse_feature)]
        issue: i32,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Take a feature out of its milestone
    Remove(FeatureRef),
    /// Give a milestone a new name
    Rename {
        /// The milestone's number (`1` or `M1`)
        #[arg(value_parser = names::parse_milestone)]
        milestone: i64,
        new: String,
    },
    /// The G4 Demo bar for one milestone, measured from Postgres (reads only)
    Report {
        /// The milestone's number (`1` or `M1`)
        #[arg(value_parser = names::parse_milestone)]
        milestone: i64,
    },
    /// List the milestones
    List {
        #[arg(long)]
        json: bool,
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
    /// Choose the agent CLI of a bug; `none` clears (F407)
    Agent {
        /// The bug's issue number (not the id of `show`)
        issue: i32,
        #[arg(value_parser = agent_words())]
        agent: String,
        /// The repository `owner/name` or its name, if several have a bug <issue>
        #[arg(long)]
        repo: Option<String>,
    },
    /// Work on this bug next: its next step starts first
    Start {
        /// The bug's issue number (not the id of `show`)
        issue: i32,
        /// The repository's name, if several have a bug <issue>
        #[arg(long)]
        repo: Option<String>,
    },
}

#[derive(Subcommand)]
enum StepCommand {
    /// Run a step in a container (exit 0 succeeded, 1 failed, 3 same input as an earlier run)
    Run(Box<b42_runner::cli::StepRunArgs>),
    /// Print a run's transcript as readable lines until the run ends
    Follow { run_id: i64 },
}

/// `b42 db rotate-password` (SYS-67).
async fn rotate_password() -> anyhow::Result<i32> {
    use b42_store::rotate;
    let options = rotate::rotation_options(&rotate::Keychain)?;
    let at = format!("{}:{}", options.get_host(), options.get_port());
    let item = b42_store::database::keychain_item();
    rotate::rotate_password(options, &rotate::Keychain, &item).await?;
    println!("new password for the database at {at}, in Keychain item {item}");
    if std::env::var_os(b42_store::DATABASE_URL_ENV).is_some() {
        println!(
            "unset {}: it holds the old password",
            b42_store::DATABASE_URL_ENV
        );
    }
    Ok(0)
}

/// `b42 up`: bureau42's own herdr, never the owner's.
fn up(attach: bool) -> anyhow::Result<i32> {
    use std::os::unix::process::CommandExt;
    let herdr = b42_herdr::Herdr::from_env()?;
    let exe = std::env::current_exe()?;
    // ADR-0022: with a release installed, everything goes through `current`.
    let current = b42::release::current(&b42_herdr::home_dir());
    let (exe, bin_dir) = if current.join("b42").exists() {
        (current.join("b42"), Some(current))
    } else {
        let dir = exe.parent().map(std::path::Path::to_path_buf);
        (exe, dir)
    };
    let database_url = std::env::var(b42_store::DATABASE_URL_ENV).ok();
    // Without the URL, the daemon and the panes read the Keychain themselves.
    if let Err(e) = b42_store::database_options() {
        eprintln!("b42: warning: {e:#}; the daemon and the Inbox pane cannot reach the database");
    }
    let r = b42_herdr::instance::up(
        &herdr,
        &b42_herdr::instance::UpOpts {
            b42: exe,
            bin_dir,
            database_url,
            home: b42_herdr::home_dir(),
        },
    )?;
    if r.config_written {
        println!("wrote {}", herdr.config_file().display());
    }
    println!(
        "bureau42's herdr is up ({})",
        if r.server_started {
            "started"
        } else {
            "was running"
        }
    );
    if attach {
        let err = b42_herdr::instance::attach_command(&herdr).exec();
        anyhow::bail!("cannot start herdr: {err}");
    }
    println!(
        "open it with: b42 up --attach   (or: {})",
        b42_herdr::instance::attach_hint(&herdr)
    );
    Ok(0)
}

/// Run a future from the panes' blocking event loop. The loop runs on a
/// runtime worker, so it must step out of the scheduler first.
fn block<T>(f: impl std::future::Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

fn block_answer(
    f: impl std::future::Future<Output = Result<(), b42_inbox::AnswerError>>,
) -> Result<(), b42_inbox::AnswerError> {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

/// The selection both panes of the Plan tab share: the row of `plan_view`.
struct PlanSelection(sqlx::PgPool);

impl b42_board::plan::Shared for PlanSelection {
    fn selected(&mut self) -> anyhow::Result<Option<i64>> {
        block(b42_board::db::load_selected(&self.0))
    }

    fn select(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_board::db::save_selected(&self.0, feature))
    }

    fn selected_bug(&mut self) -> anyhow::Result<Option<i64>> {
        block(b42_board::db::load_selected_bug(&self.0))
    }

    fn select_bug(&mut self, bug: i64) -> anyhow::Result<()> {
        block(b42_board::db::save_selected_bug(&self.0, bug))
    }

    fn window(&mut self) -> anyhow::Result<(Option<String>, Option<String>)> {
        block(b42_board::db::load_window(&self.0))
    }

    fn set_window(&mut self, link: Option<&str>, open: Option<&str>) -> anyhow::Result<()> {
        block(b42_board::db::save_window(&self.0, link, open))
    }
}

/// The key `p` of the board: the pause and resume of the commands, via `board`.
struct BoardWriter(sqlx::PgPool);

/// The login name, found as `b42 pause` finds it.
fn login() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

impl b42_board::model::Writer for BoardWriter {
    fn pause(&mut self, note: Option<&str>) -> anyhow::Result<()> {
        block(b42_board::db::pause_from_board(&self.0, &login(), note))
    }

    fn resume(&mut self) -> anyhow::Result<()> {
        block(b42_board::db::resume_from_board(&self.0, &login()))
    }
}

/// The auto mode keys of the board: the same functions as `b42 auto`.
struct BoardAutoWriter(sqlx::PgPool);

impl b42_board::auto::AutoWriter for BoardAutoWriter {
    fn on(&mut self, lasting: std::time::Duration) -> anyhow::Result<()> {
        block(b42_auto::switch::on(&self.0, Some(lasting)))
    }

    fn off(&mut self) -> anyhow::Result<()> {
        block(async {
            b42_auto::switch::off(&self.0).await?;
            // The board shows the list now, as `b42 auto off` prints it.
            b42_auto::review::list_opened(&self.0).await
        })
    }

    fn keep(&mut self, number: i64) -> anyhow::Result<()> {
        block(b42_auto::review::keep(&self.0, number))
    }

    fn undo(&mut self, number: i64) -> anyhow::Result<()> {
        block(b42_auto::review::undo(&self.0, number))
    }
}

/// The planning keys of the Plan tab: the same functions the commands call.
struct PlanWriter(sqlx::PgPool);

impl b42_board::plan::Writer for PlanWriter {
    fn earlier(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::roadmap::earlier(&self.0, feature))
    }

    fn later(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::roadmap::later(&self.0, feature))
    }

    fn park(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::roadmap::park(&self.0, feature))
    }

    fn release(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::roadmap::release(&self.0, feature))
    }

    fn add(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::milestone::add(&self.0, milestone, feature))
    }

    fn move_to(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::milestone::move_to(&self.0, milestone, feature))
    }

    fn remove(&mut self, feature: i64) -> anyhow::Result<()> {
        block(b42_feature::milestone::remove(&self.0, feature))
    }

    fn new_milestone(&mut self, name: &str, demo: &str) -> anyhow::Result<()> {
        block(b42_feature::milestone::create(&self.0, name, demo))?;
        Ok(())
    }

    fn new_idea(
        &mut self,
        feature: Option<i64>,
        milestone: Option<i64>,
        text: &str,
    ) -> anyhow::Result<()> {
        block(async {
            let repo = b42_board::plan::idea_repo(&self.0, feature).await?;
            let milestone = milestone.map(|m| (&self.0, m));
            b42::feature::new_idea(&GhCli, &repo, text, milestone).await?;
            Ok(())
        })
    }

    fn set_agent(&mut self, target: &AgentTarget, agent: Option<&str>) -> anyhow::Result<()> {
        block(b42_store::agent_choice::set(&self.0, target, agent))
    }

    fn start_bug(&mut self, issue: i32, repo: &str) -> anyhow::Result<()> {
        block(async {
            b42_store::first::choose(&self.0, issue, Some(repo)).await?;
            Ok(())
        })
    }
}

/// `b42 plan` and `b42 plan-selected`: the same data and keys, drawn by `wrap`'s pane.
async fn plan_pane<P>(demo: bool, wrap: fn(b42_board::plan::PlanApp) -> P) -> anyhow::Result<i32>
where
    P: b42_board::tui::Pane<Data = b42_board::PlanView>,
{
    if demo {
        let app = b42_board::plan::PlanApp::new(b42_board::demo::plan());
        b42_board::tui::run(wrap(app), || Ok(b42_board::demo::plan()))?;
    } else {
        let pool = b42_store::connect_pane_from_env().await?;
        let app = b42_board::plan::PlanApp::new(b42_board::db::load_plan(&pool).await?)
            .with_shared(Box::new(PlanSelection(pool.clone())))
            .with_writer(Box::new(PlanWriter(pool.clone())));
        b42_board::tui::run(wrap(app), || block(b42_board::db::load_plan(&pool)))?;
    }
    Ok(0)
}

/// `b42 cost --line`: the cost line of the runs tab. Like `b42 status --line` it never fails:
/// a database that cannot be read gives a line that says so. `watch` prints it again every 30 s.
async fn cost_line(demo: bool, watch: bool) -> anyhow::Result<i32> {
    loop {
        let line = if demo {
            b42_board::demo::cost().line()
        } else {
            match b42_store::connect_pane_from_env().await {
                Ok(pool) => b42_board::db::load_cost_line(&pool)
                    .await
                    .unwrap_or_else(|e| format!("cost  unavailable: {e:#}")),
                Err(e) => format!("cost  unavailable: {e:#}"),
            }
        };
        if !watch {
            println!("{line}");
            return Ok(0);
        }
        // Clear the pane, then the line: the pane is two or three rows tall.
        println!("\x1b[2J\x1b[H{line}");
        std::io::Write::flush(&mut std::io::stdout())?;
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    }
}

async fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Command::Deploy(args) => b42::deploy::command(args).await,
        Command::Install(args) => b42::install::command(args).await,
        Command::Supervise => b42::supervise::command().await,
        Command::Migrate { database } => {
            let pool = match database {
                None => b42_store::connect_from_env().await?,
                Some(name) => {
                    let options = b42_store::database_options()?.database(&name);
                    let pool = b42_store::connect_with(options).await?;
                    let got: String = sqlx::query_scalar("select current_database()")
                        .fetch_one(&pool)
                        .await?;
                    anyhow::ensure!(got == name, "connected to {got}, not to {name}");
                    pool
                }
            };
            b42_store::migrate(&pool).await?;
            println!("migrated");
            Ok(0)
        }
        Command::Pause { note } => b42::pause::pause_command(note.as_deref()).await,
        Command::Resume => b42::pause::resume_command().await,
        Command::Auto(c) => b42::auto::command(c).await,
        Command::Repo(c) => {
            c.execute(&b42_store::connect_from_env().await?).await?;
            Ok(0)
        }
        Command::Queue(c) => {
            let pool = b42_store::connect_from_env().await?;
            c.execute(&pool, &b42_queue::GhCli::default()).await?;
            Ok(0)
        }
        Command::Monitor { now } => {
            let pool = b42_store::connect_from_env().await?;
            if now {
                let n = b42_feature::monitor::run_now(&pool).await?;
                println!("daily run due now in {n} repositories");
            }
            for line in b42_feature::monitor::status(&pool).await? {
                println!("{line}");
            }
            Ok(0)
        }
        Command::Board { demo } => {
            if demo {
                let app = b42_board::model::App::new(b42_board::demo::board());
                b42_board::tui::run(app, || Ok(b42_board::demo::board()))?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                // A first read that fails is an error; later ones show in the pane.
                let mut app = b42_board::model::App::new(b42_board::db::load_board(&pool).await?)
                    .with_writer(Box::new(BoardWriter(pool.clone())))
                    .with_auto_writer(Box::new(BoardAutoWriter(pool.clone())));
                if let Some(link) = HerdrLink::from_env(Role::Panel) {
                    app = app.with_link(Rc::new(RefCell::new(link)));
                }
                b42_board::tui::run(app, || block(b42_board::db::load_board(&pool)))?;
            }
            Ok(0)
        }
        Command::Steps { demo } => {
            if demo {
                let pane = b42_board::tui::StepsPane(b42_board::demo::steps());
                b42_board::tui::run(pane, || Ok(b42_board::demo::steps()))?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                let pane = b42_board::tui::StepsPane(b42_board::db::load_steps(&pool).await?);
                b42_board::tui::run(pane, || block(b42_board::db::load_steps(&pool)))?;
            }
            Ok(0)
        }
        Command::Prs { demo } => {
            if demo {
                let pane = b42_board::prs::PrsApp::new(b42_board::demo::prs());
                b42_board::tui::run(pane, || Ok(b42_board::demo::prs()))?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                let pane = b42_board::prs::PrsApp::new(b42_board::db::load_prs(&pool).await?);
                b42_board::tui::run(pane, || block(b42_board::db::load_prs(&pool)))?;
            }
            Ok(0)
        }
        Command::Cost { demo, line, watch } => {
            if line {
                return cost_line(demo, watch).await;
            }
            if demo {
                let pane = b42_board::cost::CostApp::new(b42_board::demo::cost());
                b42_board::tui::run(pane, || Ok(b42_board::demo::cost()))?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                let pane = b42_board::cost::CostApp::new(b42_board::db::load_cost(&pool).await?);
                b42_board::tui::run(pane, || block(b42_board::db::load_cost(&pool)))?;
            }
            Ok(0)
        }
        Command::Db {
            command: Some(DbCommand::RotatePassword),
            ..
        } => rotate_password().await,
        Command::Db { demo, .. } => {
            if demo {
                let pane = b42_board::dbpane::DbApp::new(b42_board::demo::db());
                b42_board::tui::run(pane, || Ok(b42_board::demo::db()))?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                let pane = b42_board::dbpane::DbApp::new(b42_board::db::load_db(&pool).await?);
                b42_board::tui::run(pane, || block(b42_board::db::load_db(&pool)))?;
            }
            Ok(0)
        }
        Command::Plan { demo } => plan_pane(demo, |app| app).await,
        Command::PlanSelected { demo } => plan_pane(demo, b42_board::tui::SelectedPane).await,
        Command::Status { line: _ } => {
            println!("{}", b42::status::line().await);
            Ok(0)
        }
        // A code other than 0 exits at once, without waiting for a Keychain read still running.
        Command::Stuck => Ok(b42::stuck::command().await),
        Command::Inbox(args) if args.command.is_none() => {
            use b42_board::inbox::{Answerer, InboxPane};
            if args.demo {
                // Answers only hide the item for this run; nothing is stored.
                let gone = std::rc::Rc::new(std::cell::RefCell::new(Vec::<i64>::new()));
                let hide = gone.clone();
                let answer: Answerer = Box::new(move |id, _, _| {
                    hide.borrow_mut().push(id);
                    Ok(())
                });
                let pane = InboxPane::new(b42_board::demo::inbox(), answer);
                b42_board::tui::run(pane, move || {
                    let mut items = b42_board::demo::inbox();
                    items.retain(|i| !gone.borrow().contains(&i.id));
                    Ok(items)
                })?;
            } else {
                let pool = b42_store::connect_pane_from_env().await?;
                let items = b42_board::db::load_inbox(&pool).await?;
                // The same call as `b42 inbox answer`.
                let p = pool.clone();
                let answer: Answerer = Box::new(move |id, option, note| {
                    block_answer(b42_inbox::store::answer(&p, id, option, note))
                });
                let mut pane = InboxPane::new(items, answer);
                pane.set_pause(b42_board::db::load_pause(&pool).await?);
                if let Some(link) = HerdrLink::from_env(Role::Inbox) {
                    pane = pane.with_link(Rc::new(RefCell::new(link)));
                }
                b42_board::tui::run(b42_board::tui::PausedInbox(pane), || {
                    block(async {
                        Ok((
                            b42_board::db::load_inbox(&pool).await?,
                            b42_board::db::load_pause(&pool).await?,
                        ))
                    })
                })?;
            }
            Ok(0)
        }
        Command::Inbox(args) => b42_inbox::cli::run(args).await,
        Command::Step(StepCommand::Run(mut args)) => {
            // The agent, model and effort of this step from `[agent]` of $B42_CONFIG; a flag wins.
            let route = b42_agents::Registry::from_env()?
                .route_for(args.step.as_str(), args.agent.as_deref());
            args.model = args.model.or(route.model);
            args.effort = args.effort.or(route.effort);
            b42_runner::cli::run(*args, route.agent.as_ref()).await
        }
        Command::Step(StepCommand::Follow { run_id }) => {
            // The adapter of the run's row, whatever the settings route the step to now.
            b42_runner::follow::run(|recorded| b42_agents::recorded_agent(recorded).ok(), run_id)
                .await
        }
        Command::Up { attach } => up(attach),
        Command::Down => {
            let herdr = b42_herdr::Herdr::from_env()?;
            if b42_herdr::instance::down(&herdr)? {
                println!("stopped bureau42's herdr");
            } else {
                println!("bureau42's herdr is not running");
            }
            Ok(0)
        }
        Command::Adopt { issue, repo } => b42::adopt::command(issue, repo.as_deref()).await,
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
                BugCommand::Start { issue, repo } => {
                    start_bug(&pool, issue, repo.as_deref()).await?
                }
                BugCommand::Agent { issue, agent, repo } => {
                    let agent = b42::agent_choice::choice(&agent);
                    let said =
                        b42::agent_choice::set_bug(&pool, issue, repo.as_deref(), agent).await?;
                    println!("{said}");
                }
            }
            Ok(0)
        }
        Command::Feature(args) => feature(args).await,
        Command::Milestone { command } => milestone(command).await,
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
        Command::Demo {
            command: DemoCommand::SeedFeature { n, repo },
        } => {
            // Refuse an unknown idea before the repo lookup or any gh call.
            b42::seeds::feature_idea(n)?;
            let repo = resolve_repo(repo).await?;
            demo::check_repo_name(&repo)?;
            match b42_store::connect_from_env().await {
                Ok(pool) => demo::check_no_live_feature(&pool, &repo, n).await?,
                Err(_) => eprintln!(
                    "b42: no database, checked open GitHub issues only for an existing feature"
                ),
            }
            println!("{}", demo::seed_feature(&GhCli, &repo, n)?);
            Ok(0)
        }
        Command::Demo {
            command: DemoCommand::SeedMilestone { repo },
        } => {
            let repo = resolve_repo(repo).await?;
            let pool = b42_store::connect_from_env().await?;
            println!("{}", demo::seed_milestone(&GhCli, &pool, &repo).await?);
            Ok(0)
        }
        Command::Demo {
            command: DemoCommand::Break(t),
        } => {
            let remote = Remote::new(demo::remote_url(&t.repo));
            let pool = b42_store::connect_from_env().await?;
            println!(
                "{}",
                demo::seed_break(&remote, &pool, &t.repo, t.yes).await?
            );
            Ok(0)
        }
    }
}

/// `b42 bug start` (F188): put the bug first, then say what it waits for.
async fn start_bug(pool: &sqlx::PgPool, issue: i32, repo: Option<&str>) -> anyhow::Result<()> {
    use b42_store::{first, usage};
    // Before the choice: a bad window size must change nothing.
    let window_pu = usage::window_pu_from_env()?;
    // A dropped bug is recorded again first: `choose` refuses it (#456).
    b42::restart::dropped_bug(pool, issue, repo).await?;
    let bug = first::choose(pool, issue, repo).await?;
    // Said before the wait is read: the choice is recorded even if that read fails.
    println!("bug {}#{} is first", bug.repo, bug.issue);
    match first::waits_for(pool, window_pu).await? {
        Some(wait) => println!("it waits: {wait}"),
        None => println!("it starts on the daemon's next pass"),
    }
    Ok(())
}

/// `--repo`, or the only registered repository.
async fn resolve_repo(repo: Option<String>) -> anyhow::Result<String> {
    if let Some(r) = repo {
        return Ok(r);
    }
    let pool = b42_store::connect_from_env().await?;
    let mut repos: Vec<String> = sqlx::query_scalar("select github from repos order by id")
        .fetch_all(&pool)
        .await?;
    if repos.len() != 1 {
        return b42::refuse(format!(
            "{} repositories are registered; pass --repo owner/name",
            repos.len()
        ));
    }
    Ok(repos.remove(0))
}

/// `b42 feature <n>`: the rail pane, or with `--spec` the spec pane, of a feature workspace.
async fn feature_pane(n: i32, repo: Option<&str>, spec: bool, demo: bool) -> anyhow::Result<i32> {
    use b42_board::feature::{FeatureApp, Mode};
    let mode = if spec { Mode::Spec } else { Mode::Rail };
    if demo {
        let pane = FeatureApp::new(b42_board::feature::demo(), mode);
        b42_board::tui::run(pane, || Ok(b42_board::feature::demo()))?;
        return Ok(0);
    }
    let pool = b42_store::connect_pane_from_env().await?;
    let id = match b42_board::db::resolve_feature(&pool, n, repo).await {
        Ok(id) => id,
        Err(e) => return b42::refuse(format!("{e:#}")),
    };
    let pane = FeatureApp::new(b42_board::db::load_feature(&pool, id).await?, mode);
    b42_board::tui::run(pane, || block(b42_board::db::load_feature(&pool, id)))?;
    Ok(0)
}

/// `b42 milestone ...` (SYS-50, SYS-51): milestones are rows in Postgres; no pull request.
async fn milestone(command: MilestoneCommand) -> anyhow::Result<i32> {
    use b42_feature::milestone;
    let pool = b42_store::connect_from_env().await?;
    match command {
        MilestoneCommand::New { name, demo } => {
            let id = milestone::create(&pool, &name, &demo).await?;
            println!("milestone: {} {} (open)", names::milestone(id), name.trim());
        }
        MilestoneCommand::Add {
            milestone: g,
            issue,
            repo,
        } => {
            let id = b42_board::db::resolve_feature(&pool, issue, repo.as_deref()).await?;
            milestone::add(&pool, g, id).await?;
            println!(
                "milestone: {} added to {}",
                names::feature(issue),
                names::milestone(g)
            );
        }
        MilestoneCommand::Move {
            milestone: g,
            issue,
            repo,
        } => {
            let id = b42_board::db::resolve_feature(&pool, issue, repo.as_deref()).await?;
            milestone::move_to(&pool, g, id).await?;
            println!(
                "milestone: {} moved to {}",
                names::feature(issue),
                names::milestone(g)
            );
        }
        MilestoneCommand::Remove(FeatureRef { issue, repo }) => {
            let id = b42_board::db::resolve_feature(&pool, issue, repo.as_deref()).await?;
            milestone::remove(&pool, id).await?;
            println!(
                "milestone: {} removed from its milestone",
                names::feature(issue)
            );
        }
        MilestoneCommand::Rename { milestone: g, new } => {
            milestone::rename(&pool, g, &new).await?;
            println!(
                "milestone: {} renamed to {}",
                names::milestone(g),
                new.trim()
            );
        }
        MilestoneCommand::Report { milestone: m } => {
            print!("{}", b42::milestone_report::run(&pool, m).await?);
        }
        MilestoneCommand::List { json } => {
            let gs = milestone::list(&pool).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&gs)?);
            } else {
                for g in &gs {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        names::milestone(g.id),
                        g.name,
                        g.state,
                        g.features,
                        g.demo
                    );
                }
            }
        }
    }
    Ok(0)
}

/// `b42 feature earlier|later|park|release` (F149): then say where the feature is.
async fn plan_feature(plan: Plan, feature: FeatureRef) -> anyhow::Result<i32> {
    use b42_feature::roadmap;
    let pool = b42_store::connect_from_env().await?;
    let id = b42_board::db::resolve_feature(&pool, feature.issue, feature.repo.as_deref()).await?;
    match plan {
        Plan::Earlier => roadmap::earlier(&pool, id).await?,
        Plan::Later => roadmap::later(&pool, id).await?,
        Plan::Park => roadmap::park(&pool, id).await?,
        Plan::Release(None) => roadmap::release(&pool, id).await?,
        Plan::Release(Some(ref agent)) => b42::agent_choice::release_on(&pool, id, agent).await?,
    }
    let at = match roadmap::place(&pool, id).await? {
        Some(place) => format!("next {place}"),
        None => "later".to_owned(),
    };
    println!("feature: {} is {at}", names::feature(feature.issue));
    Ok(0)
}

/// The features in the order of `b42 feature list`, each with its column: done,
/// now, next by the owner's order, later, dropped; else as recorded.
async fn by_column(
    pool: &sqlx::PgPool,
    features: Vec<b42_feature::store::Feature>,
) -> anyhow::Result<Vec<(b42_feature::store::Feature, String)>> {
    use b42_feature::roadmap::{self, Column};
    let marks: Vec<(i64, bool, Option<i64>)> =
        sqlx::query_as("select id, started_at is not null, next_rank from features")
            .fetch_all(pool)
            .await?;
    let marks: std::collections::HashMap<i64, (bool, Option<i64>)> = marks
        .into_iter()
        .map(|(id, started, rank)| (id, (started, rank)))
        .collect();
    let mut rows = Vec::new();
    for f in features {
        let (started, rank) = marks.get(&f.id).copied().unwrap_or_default();
        let column = roadmap::column(f.state()?, started, rank.is_some());
        let key = match column {
            Some(Column::Done) => (0, None),
            Some(Column::Now) => (1, None),
            Some(Column::Next) => (2, rank),
            Some(Column::Later) => (3, None),
            None => (4, None),
        };
        rows.push((key, column, f));
    }
    // Stable: within a group without a rank the recorded order stays.
    rows.sort_by_key(|(key, ..)| *key);
    let mut place = 0;
    Ok(rows
        .into_iter()
        .map(|(_, column, f)| {
            let text = match column {
                Some(Column::Done) => "done".to_owned(),
                Some(Column::Now) => "now".to_owned(),
                Some(Column::Next) => {
                    place += 1;
                    format!("next {place}")
                }
                Some(Column::Later) => "later".to_owned(),
                None => "-".to_owned(),
            };
            (f, text)
        })
        .collect())
}

async fn feature(args: FeatureArgs) -> anyhow::Result<i32> {
    match (args.command, args.text) {
        (Some(FeatureCommand::Report { issue }), _) => {
            let pool = b42_store::connect_from_env().await?;
            print!(
                "{}",
                b42::report::run(&pool, args.repo.as_deref(), issue).await?
            );
            Ok(0)
        }
        (Some(FeatureCommand::List { json }), _) => {
            let pool = b42_store::connect_from_env().await?;
            let fs = b42_feature::store::list(&pool).await?;
            // F407: a chosen agent is shown, and only then.
            let agents = b42_store::agent_choice::all(&pool).await?;
            let chosen = |id| agents.get(&b42_store::agent_choice::Target::Feature(id));
            if json {
                let mut list = serde_json::to_value(&fs)?;
                for (row, f) in list.as_array_mut().into_iter().flatten().zip(&fs) {
                    if let Some(agent) = chosen(f.id) {
                        row["agent"] = agent.as_str().into();
                    }
                }
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for (f, column) in by_column(&pool, fs).await? {
                    let agent = chosen(f.id).map_or_else(String::new, |a| format!("\t{a}"));
                    println!(
                        "{}\t{} {}\t{}\t{}\t{column}{agent}",
                        f.id,
                        f.repo_name,
                        names::feature(f.issue_number),
                        f.state,
                        f.title
                    );
                }
            }
            Ok(0)
        }
        (Some(FeatureCommand::Earlier(f)), _) => plan_feature(Plan::Earlier, f).await,
        (Some(FeatureCommand::Later(f)), _) => plan_feature(Plan::Later, f).await,
        (Some(FeatureCommand::Park(f)), _) => plan_feature(Plan::Park, f).await,
        (Some(FeatureCommand::Release { feature, agent }), _) => {
            plan_feature(Plan::Release(agent), feature).await
        }
        (Some(FeatureCommand::Agent { work, agent, repo }), _) => {
            let pool = b42_store::connect_from_env().await?;
            let agent = b42::agent_choice::choice(&agent);
            let (issue, story) = work;
            let said =
                b42::agent_choice::set_feature(&pool, issue, story, repo.as_deref(), agent).await?;
            println!("{said}");
            Ok(0)
        }
        // `b42 feature 4`: the rail of feature 4 (G3 B4). A text of only digits is no idea.
        (None, Some(text)) if names::parse_feature(&text).is_ok() => {
            if args.milestone.is_some() {
                return b42::refuse("--milestone goes with the text of a new idea");
            }
            if args.agent.is_some() {
                return b42::refuse("to choose an agent use `b42 feature agent <n> <cli>`");
            }
            let n = names::parse_feature(&text).map_err(anyhow::Error::msg)?;
            feature_pane(n, args.repo.as_deref(), args.spec, args.demo).await
        }
        (None, Some(text)) => {
            let repo = resolve_repo(args.repo).await?;
            let issue = match (args.milestone, args.agent.as_deref()) {
                (None, None) => b42::feature::new_idea(&GhCli, &repo, &text, None).await?,
                (milestone, agent) => {
                    let pool = b42_store::connect_from_env().await?;
                    b42::feature::recorded(&GhCli, &repo, &text, &pool, milestone, agent).await?
                }
            };
            println!("feature: F{} {}", issue.number, issue.url);
            Ok(0)
        }
        (None, None) => b42::refuse("give the feature text, or `list`"),
    }
}

/// The `application_name` of this process (#318): its command without `--repo`. Free text of
/// the command line (an idea, a note) stays out of it.
fn process_name(command: &Command) -> String {
    match command {
        Command::Step(StepCommand::Follow { run_id }) => format!("b42 step follow {run_id}"),
        Command::Feature(FeatureArgs {
            command: None,
            text: Some(text),
            spec,
            ..
        }) if names::parse_feature(text).is_ok() => {
            let spec = if *spec { " --spec" } else { "" };
            format!("b42 feature {text}{spec}")
        }
        // No option comes before the subcommand, so it is the first argument.
        _ => format!("b42 {}", std::env::args().nth(1).unwrap_or_default()),
    }
}

#[tokio::main]
async fn main() {
    b42_store::settings::enable();
    let cli = Cli::parse();
    b42_store::set_application_name(process_name(&cli.command));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Command, clap::Error> {
        Cli::try_parse_from(line.split_whitespace()).map(|c| c.command)
    }

    fn feature_args(line: &str) -> FeatureArgs {
        match parse(line) {
            Ok(Command::Feature(args)) => args,
            _ => panic!("{line}"),
        }
    }

    #[test]
    fn f407_a_new_idea_and_a_release_take_an_agent() {
        let args = feature_args("b42 feature idea --agent codex");
        assert_eq!(args.agent.as_deref(), Some("codex"));
        let args = feature_args("b42 feature release F54 --agent kimi");
        assert!(matches!(
            args.command,
            Some(FeatureCommand::Release { agent: Some(a), .. }) if a == "kimi"
        ));
        let args = feature_args("b42 feature release 54");
        assert!(matches!(
            args.command,
            Some(FeatureCommand::Release { agent: None, .. })
        ));
        assert!(parse("b42 feature idea --agent gemini").is_err());
        assert!(parse("b42 feature release 54 --agent none").is_err());
    }

    #[test]
    fn f407_feature_agent_names_a_feature_or_a_story() {
        for (line, work, agent) in [
            ("b42 feature agent 54 codex", (54, None), "codex"),
            ("b42 feature agent F54 claude", (54, None), "claude"),
            ("b42 feature agent 54.2 kimi", (54, Some(2)), "kimi"),
            ("b42 feature agent F54.2 none", (54, Some(2)), "none"),
        ] {
            let got = feature_args(line).command;
            assert!(
                matches!(
                    &got,
                    Some(FeatureCommand::Agent { work: w, agent: a, .. }) if *w == work && a == agent
                ),
                "{line}"
            );
        }
        assert!(parse("b42 feature agent 54 gemini").is_err());
        assert!(parse("b42 feature agent x codex").is_err());
        assert!(parse("b42 feature agent 54").is_err());
    }

    #[test]
    fn f407_bug_agent_and_step_run_take_an_agent() {
        assert!(matches!(
            parse("b42 bug agent 7 none --repo o/r"),
            Ok(Command::Bug {
                command: BugCommand::Agent { issue: 7, ref agent, ref repo },
            }) if agent == "none" && repo.as_deref() == Some("o/r")
        ));
        assert!(parse("b42 bug agent 7 gemini").is_err());
        let step = "b42 step run --bug 1 --step fix --repo-url u --prompt-file p --pack-dir d";
        assert!(matches!(
            parse(&format!("{step} --agent codex")),
            Ok(Command::Step(StepCommand::Run(args))) if args.agent.as_deref() == Some("codex")
        ));
        assert!(parse(&format!("{step} --agent gemini")).is_err());
    }
}
