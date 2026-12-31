//! The observer (SYS-77 to SYS-79, ADR-0023): its timer, and one pass with the pane lines and
//! its own items.

use crate::stuck::{self, Kind, Look, Stuck};
use anyhow::Result;
use b42_inbox::{HerdrNotifier, Notifier};
use b42_store::heartbeat::seconds_from_env;
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, PgConnection};
use std::io::Write;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior};

/// The time to the first pass, and from one pass to the next; `$B42_OBSERVER_EVERY_S`
/// overrides it.
const EVERY: Duration = Duration::from_secs(60);

/// Start the observer beside the caller; it runs until the process ends.
///
/// Its task has a runtime and a thread of its own: a pass that blocks (the toast) then holds
/// up nothing else, and the caller's runtime does not wait at its end for a Keychain read
/// that is still running.
pub fn start() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    std::thread::Builder::new()
        .name("observer".to_owned())
        .spawn(move || runtime.block_on(watch()))?;
    Ok(())
}

async fn watch() {
    let notifier = HerdrNotifier::from_env();
    let mut memory = Memory::default();
    let every = seconds_from_env("B42_OBSERVER_EVERY_S", EVERY);
    let mut timer = tokio::time::interval_at(Instant::now() + every, every);
    // After the host slept, one pass and not all the missed ones.
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        for line in pass(b42_store::database_options, &mut memory, &notifier).await {
            // One call for the whole line; the pane may be gone already.
            let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
        }
    }
}

/// What the pane was told at the last pass.
#[derive(Debug, Default)]
pub struct Memory {
    stuck: Vec<Stuck>,
}

/// Connect as `connect` says (it may block), look once, raise and close the observer's items
/// and return the pane lines, without newlines: what became stuck, what cleared, then the sign
/// of life.
pub async fn pass<C>(connect: C, memory: &mut Memory, notifier: &dyn Notifier) -> Vec<String>
where
    C: FnOnce() -> Result<PgConnectOptions> + Send + 'static,
{
    let (mut conn, look) = match stuck::within(stuck::read(connect)).await {
        Ok(read) => read,
        Err(e) => {
            return vec![format!(
                "observer: cannot read the database: {}",
                stuck::why(&e)
            )];
        }
    };
    let written = stuck::within(async {
        close(&mut conn, &look).await?;
        raise(&mut conn, &look, notifier).await?;
        conn.close().await?;
        Ok(())
    })
    .await;

    let mut lines = compare(memory, &look);
    if let Err(e) = written {
        lines.push(format!(
            "observer: cannot write its items: {}",
            stuck::why(&e)
        ));
    }
    lines.push(format!(
        "observer: alive at {}, stuck: {}",
        look.at_shown,
        look.stuck.len()
    ));
    lines
}

/// The lines about what became stuck and what cleared since the last pass, and remember the
/// look. An excused daemon has not cleared, so it stays remembered.
fn compare(memory: &mut Memory, look: &Look) -> Vec<String> {
    let same = |a: &Stuck, b: &Stuck| a.key == b.key && a.since == b.since;
    let mut lines: Vec<String> = look
        .stuck
        .iter()
        .filter(|now| !memory.stuck.iter().any(|then| same(now, then)))
        .map(|now| now.line.clone())
        .collect();
    let mut remembered = look.stuck.clone();
    for then in std::mem::take(&mut memory.stuck) {
        if look.deploy_excuses && then.kind == Kind::Daemon {
            remembered.push(then);
        } else if !look.stuck.iter().any(|now| same(now, &then)) {
            lines.push(stuck::line(format!("{}: cleared", then.reference)));
        }
    }
    memory.stuck = remembered;
    lines
}

/// For each row whose thing is no longer in the look: close its item if still open and delete
/// the row.
async fn close(conn: &mut PgConnection, look: &Look) -> Result<()> {
    let keys: Vec<&str> = look.stuck.iter().map(|s| s.key.as_str()).collect();
    let since: Vec<Option<&str>> = look.stuck.iter().map(|s| s.since.as_deref()).collect();
    let gone: Vec<(String, i64)> = sqlx::query_as(
        "select t.key, t.inbox_item_id from stuck_things t \
         where not ($3 and t.key = 'daemon') \
           and not exists (select 1 from unnest($1::text[], $2::text[]) as l(key, since) \
                           where l.key = t.key \
                             and l.since::timestamptz is not distinct from t.since)",
    )
    .bind(keys)
    .bind(since)
    .bind(look.deploy_excuses)
    .fetch_all(&mut *conn)
    .await?;
    for (key, item) in gone {
        let mut tx = conn.begin().await?;
        sqlx::query(
            "update inbox_items set options = options || 'cleared'::text, answer = 'cleared', \
             note = 'closed by the observer: no longer stuck', answered_at = now() \
             where id = $1 and answer is null",
        )
        .bind(item)
        .execute(&mut *tx)
        .await?;
        sqlx::query("delete from stuck_things where key = $1")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

/// One item and its row for each daemon, step, queue entry or story that waits for no open
/// item and has no row yet, then the toast.
async fn raise(conn: &mut PgConnection, look: &Look, notifier: &dyn Notifier) -> Result<()> {
    for thing in &look.stuck {
        let advice = match thing.kind {
            Kind::Item => continue,
            _ if thing.waits => continue,
            Kind::Daemon => "What you can do: run `b42 down`, then `b42 up`.",
            Kind::Step => {
                "The observer repairs nothing. You can watch the step in the step's pane."
            }
            Kind::Queue => "The observer repairs nothing. You can watch the entry in the PRs pane.",
            Kind::Story => {
                "The observer repairs nothing. The story starts when a story slot is free."
            }
            Kind::Connections => {
                "The observer repairs nothing. The DB pane shows who holds the connections."
            }
        };
        let has_row: bool =
            sqlx::query_scalar("select exists(select 1 from stuck_things where key = $1)")
                .bind(&thing.key)
                .fetch_one(&mut *conn)
                .await?;
        if has_row {
            continue;
        }
        let title = stuck::line(format!("Stuck: {}", thing.line));
        let body = format!(
            "{}\n\n{advice}\n\nThe answer `ok` changes nothing. The observer closes this item \
             when it is no longer stuck.",
            thing.line
        );
        let mut tx = conn.begin().await?;
        let item: i64 = sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options) \
             values ('stuck', $1, $2, $3, '{ok}') returning id",
        )
        .bind(&thing.reference)
        .bind(&title)
        .bind(&body)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "insert into stuck_things (key, since, inbox_item_id) \
             values ($1, $2::timestamptz, $3)",
        )
        .bind(&thing.key)
        .bind(&thing.since)
        .bind(item)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        notifier.notify(&title, &thing.line);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn sys77_the_observer_looks_once_a_minute() {
        assert_eq!(super::EVERY, std::time::Duration::from_secs(60));
    }
}
