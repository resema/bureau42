//! `b42 auto on|off|review|keep|undo|replay` (F179): the switch, the lists, the review,
//! the replay.

use crate::{Refused, refuse};
use anyhow::Result;
use b42_agents::Registry;
use b42_auto::replay::Span;
use b42_auto::review::{self, Decision, Review};
use b42_auto::switch;
use b42_inbox::{Author, author_words};
use b42_wire::auto::{DecidingRun, LiveGitHub, ReleasedBuild};
use clap::Subcommand;
use sqlx::PgPool;
use std::time::Duration;

#[derive(Subcommand)]
pub enum AutoCommand {
    /// Switch auto mode on for a time; while it is on, only the end moves
    On {
        /// How long, as a number and `s`, `m`, `h` or `d` (`8h`); required
        #[arg(long = "for", value_name = "TIME")]
        lasting: Option<String>,
    },
    /// Switch auto mode off and print the critical list
    Off,
    /// The critical decisions neither kept nor undone
    Review {
        /// Every recorded decision
        #[arg(long)]
        all: bool,
    },
    /// Keep decision <N>: it is the owner's from then on
    Keep { n: i64 },
    /// Ask to undo decision <N>
    Undo { n: i64 },
    /// Judge the owner's answered items again, and act on nothing
    Replay {
        /// Items answered at or after this time (`2026-12-30T00:00:00Z`)
        #[arg(long, value_name = "TIME")]
        since: String,
        /// Items answered at or before this time; else up to now
        #[arg(long, value_name = "TIME")]
        until: Option<String>,
        /// Only these items of the span
        #[arg(long = "item", value_name = "ID", num_args = 1..)]
        items: Vec<i64>,
        /// Exit with 1 when the share of same or safer is below this
        #[arg(long, value_name = "PERCENT")]
        bar: Option<u32>,
        /// Exit with 1 when one of these is approved and was not, or the other way round
        #[arg(long, value_name = "ID", num_args = 1..)]
        critical: Vec<i64>,
    },
}

pub async fn command(command: AutoCommand) -> Result<i32> {
    match command {
        AutoCommand::On { lasting } => {
            // Before the connection: a refused command needs no database.
            let Some(text) = lasting else {
                return refuse("auto mode needs a time to stay on for: --for 8h");
            };
            let Some(lasting) = parse_time(&text) else {
                return refuse(format!(
                    "`{text}` is no time to stay on for; give a number above 0 \
                     and s, m, h or d, such as 8h"
                ));
            };
            switch::on(&connect().await?, Some(lasting)).await?;
            println!("auto mode is on for {text}");
        }
        AutoCommand::Off => {
            let pool = connect().await?;
            switch::off(&pool).await?;
            println!("auto mode is off");
            show(&pool, false).await?;
        }
        AutoCommand::Review { all } => show(&connect().await?, all).await?,
        AutoCommand::Keep { n } => {
            review::keep(&connect().await?, n).await.map_err(refusal)?;
            println!("decision {n} is kept");
        }
        AutoCommand::Undo { n } => {
            review::undo(&connect().await?, n).await.map_err(refusal)?;
            println!("undo of decision {n} is requested");
        }
        AutoCommand::Replay {
            since,
            until,
            items,
            bar,
            critical,
        } => {
            let span = Span {
                since,
                until,
                items,
            };
            return replay(&span, bar, &critical).await;
        }
    }
    Ok(0)
}

/// The replay with the live ports of the daemon. Docker, the Keychain and GitHub are only
/// reached when an item needs them.
async fn replay(span: &Span, bar: Option<u32>, critical: &[i64]) -> Result<i32> {
    let pool = connect().await?;
    let run = DecidingRun::from_env(pool.clone(), &Registry::from_env()?)?;
    let github = LiveGitHub {
        pool,
        gh: b42_wire::gh::Gh::default(),
        self_repo: run.self_repo.clone(),
    };
    let report = b42_wire::auto::replay(&run, &github, &ReleasedBuild, span).await?;
    print!("{}", report.render());
    Ok(report.exit_code(bar, critical))
}

async fn connect() -> Result<PgPool> {
    b42_store::connect_from_env().await
}

/// An error of keep or undo that is not the database's is a refusal.
fn refusal(e: anyhow::Error) -> anyhow::Error {
    if e.downcast_ref::<sqlx::Error>().is_some() {
        e
    } else {
        Refused(format!("{e:#}")).into()
    }
}

/// `8h`, `1m`: a whole number above 0 and its unit.
fn parse_time(text: &str) -> Option<Duration> {
    let unit = text.chars().last()?;
    let seconds: u64 = match unit {
        's' => 1,
        'm' => 60,
        'h' => 60 * 60,
        'd' => 24 * 60 * 60,
        _ => return None,
    };
    let number: u64 = text.strip_suffix(unit)?.parse().ok()?;
    let seconds = number.checked_mul(seconds).filter(|s| *s > 0)?;
    Some(Duration::from_secs(seconds))
}

/// Print the critical list, or with `all` every decision, and remember that it was opened.
async fn show(pool: &PgPool, all: bool) -> Result<()> {
    let (decisions, none) = if all {
        (
            review::all_decisions(pool).await?,
            "no decisions are recorded",
        )
    } else {
        (
            review::critical_list(pool).await?,
            "no critical decisions wait for review",
        )
    };
    if decisions.is_empty() {
        println!("{none}");
    }
    for d in &decisions {
        print!("{}", entry(d));
    }
    review::list_opened(pool).await
}

/// One decision, its texts unshortened.
fn entry(d: &Decision) -> String {
    let author = author_words(Author::Bureau42 {
        decision: d.number,
        kept: d.review == Some(Review::Kept),
    });
    let state = match d.review {
        Some(Review::Kept) => "kept",
        Some(Review::Undone) => "undone",
        None if d.offers_undo => "open: keep or undo",
        None => "open: keep only",
    };
    format!(
        "\ndecision {} ({state})\n  question: {}\n  answer: {}\n  by: {author}\n  why: {}\n  \
         undo: {}\n",
        d.number, d.asked, d.answer, d.why, d.undo
    )
}
