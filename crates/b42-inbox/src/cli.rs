//! The `b42 inbox` subcommands.

use crate::notify::Notifier;
use crate::store::{self, AnswerError, NewItem};
use crate::{render, tui};
use b42_store::pause;
use clap::{Args, Subcommand};
use sqlx::PgPool;
use std::io::Write;

#[derive(Args)]
pub struct InboxArgs {
    /// Without one, `b42 inbox` runs the inbox pane (the binary does that)
    #[command(subcommand)]
    pub command: Option<InboxCommand>,
    /// Pane with fake data, no database (only without a subcommand)
    #[arg(long)]
    pub demo: bool,
}

#[derive(Subcommand)]
pub enum InboxCommand {
    /// Raise an item; prints its id
    Add {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        subject: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        body: String,
        #[arg(long = "option")]
        options: Vec<String>,
    },
    /// List open items
    List {
        /// Include answered items
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Answer an item with one of its options; `send back` and a question's `answer` need a note
    Answer {
        id: i64,
        option: String,
        /// Free text that goes with the answer (SYS-20)
        #[arg(long)]
        note: Option<String>,
    },
    /// Open items as a Markdown summary
    Batch,
    /// Interactive list of open items
    Tui {
        /// Print one frame as plain text and exit
        #[arg(long)]
        render_once: bool,
        #[arg(long, default_value_t = 80)]
        width: u16,
        #[arg(long, default_value_t = 24)]
        height: u16,
    },
}

/// Exit codes: 0 ok, 1 failure, 2 invalid input, 3 already answered, 4 unknown id.
pub const EXIT_INVALID: i32 = 2;
pub const EXIT_ANSWERED: i32 = 3;
pub const EXIT_UNKNOWN: i32 = 4;

/// The input check that needs no database; exit 2 before connecting.
pub fn precheck(cmd: &InboxCommand) -> Result<(), String> {
    if let InboxCommand::Add {
        kind,
        subject,
        title,
        body,
        options,
    } = cmd
    {
        new_item(kind, subject, title, body, options).validate()?;
    }
    Ok(())
}

fn new_item(kind: &str, subject: &str, title: &str, body: &str, options: &[String]) -> NewItem {
    NewItem {
        kind: kind.into(),
        subject: subject.into(),
        title: title.into(),
        body: body.into(),
        options: options.to_vec(),
    }
}

/// Run one subcommand; returns the exit code. Output goes to `out`.
pub async fn execute(
    cmd: InboxCommand,
    pool: &PgPool,
    notifier: &dyn Notifier,
    out: &mut dyn Write,
) -> anyhow::Result<i32> {
    match cmd {
        InboxCommand::Add {
            kind,
            subject,
            title,
            body,
            options,
        } => {
            let item = new_item(&kind, &subject, &title, &body, &options);
            if let Err(e) = item.validate() {
                eprintln!("b42: {e}");
                return Ok(EXIT_INVALID);
            }
            let id = store::add(pool, &item).await?;
            writeln!(out, "{id}")?;
            notifier.notify(&format!("{subject} needs you"), &title);
            Ok(0)
        }
        InboxCommand::List { all, json } => {
            let items = store::list(pool, all).await?;
            if json {
                writeln!(out, "{}", serde_json::to_string(&items)?)?;
            } else {
                if let Some(p) = pause::current(pool).await? {
                    writeln!(out, "{}", p.text())?;
                }
                for i in &items {
                    writeln!(out, "{}", render::list_line(i))?;
                }
            }
            Ok(0)
        }
        InboxCommand::Answer { id, option, note } => {
            match store::answer(pool, id, &option, note.as_deref()).await {
                Ok(()) => Ok(0),
                Err(AnswerError::NoteRequired) => {
                    eprintln!("b42: '{option}' needs a note: add --note \"...\"");
                    Ok(EXIT_INVALID)
                }
                Err(AnswerError::InvalidOption) => {
                    eprintln!("b42: '{option}' is not an option of #{id}");
                    Ok(EXIT_INVALID)
                }
                Err(AnswerError::AlreadyAnswered) => {
                    eprintln!("b42: #{id} is already answered");
                    Ok(EXIT_ANSWERED)
                }
                Err(AnswerError::UnknownId) => {
                    eprintln!("b42: no item #{id}");
                    Ok(EXIT_UNKNOWN)
                }
                Err(AnswerError::Db(e)) => Err(anyhow::anyhow!(e)),
            }
        }
        InboxCommand::Batch => {
            let items = store::list(pool, false).await?;
            let pause = pause::current(pool).await?.map(|p| p.text());
            write!(out, "{}", render::batch(&items, pause.as_deref()))?;
            Ok(0)
        }
        InboxCommand::Tui {
            render_once,
            width,
            height,
        } => {
            if render_once {
                write!(out, "{}", tui::render_once(pool, width, height).await?)?;
            } else {
                tui::run(pool).await?;
            }
            Ok(0)
        }
    }
}

/// Entry point for `b42 inbox`: connect, run with the herdr notifier.
pub async fn run(args: InboxArgs) -> anyhow::Result<i32> {
    let Some(command) = args.command else {
        anyhow::bail!("no subcommand: the inbox pane is run by the b42 binary");
    };
    if let Err(e) = precheck(&command) {
        eprintln!("b42: {e}");
        return Ok(EXIT_INVALID);
    }
    let pool = b42_store::connect_from_env().await?;
    let mut out = std::io::stdout();
    execute(command, &pool, &crate::HerdrNotifier::from_env(), &mut out).await
}
