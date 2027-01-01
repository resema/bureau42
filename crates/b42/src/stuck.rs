//! The look for what is stuck (SYS-70 to SYS-76, ADR-0023): the rules, the limits and the
//! lines of `b42 stuck`. The observer uses the same look.

use anyhow::{Context, Result};
use b42_feature::sched::NEEDS_RUN;
use b42_store::{heartbeat, refs};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, PgConnection};
use std::time::Duration;

/// A daemon is stuck with a heartbeat this old; `$B42_DAEMON_SILENT_S` overrides it.
pub const DAEMON_SILENT: Duration = Duration::from_secs(2 * 60);
/// A deploy excuses a silent daemon while its hold is at most this old.
pub const DEPLOY_EXCUSES: Duration = Duration::from_secs(60 * 60);
/// An Inbox item is stuck when open this long.
pub const ITEM_OPEN: Duration = Duration::from_secs(10 * 60);
/// A step run is stuck when running this long.
pub const STEP_RUNNING: Duration = Duration::from_secs(30 * 60);
/// A queue entry is stuck after this long without a change.
pub const QUEUE_STILL: Duration = Duration::from_secs(30 * 60);
/// A story is stuck after waiting this long for a story slot (#259, ASSUMPTION: the limit), or
/// after its runs were refused for this long (#386, ASSUMPTION: the same limit).
pub const SLOT_WAIT: Duration = Duration::from_secs(60 * 60);

/// The limit instead of [`QUEUE_STILL`] for an entry in `checking` while a queue run holds
/// its repository: the run waits for CI. ASSUMPTION: a normal CI run ends within it.
pub const QUEUE_CI: Duration = Duration::from_secs(60 * 60);
/// How long a look may take to read the database, the Keychain included.
const BUDGET: Duration = Duration::from_secs(10);

/// What kind of thing is stuck, in the order the kinds are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Daemon,
    Item,
    Step,
    Queue,
    Story,
    /// More than 80 % of the server's connections are in use (#318).
    Connections,
}

/// One stuck thing.
#[derive(Debug, Clone)]
pub struct Stuck {
    pub kind: Kind,
    /// `daemon`, `item <id>`, `run <id>`, `queue <id>`, `story <feature id>/<story id>` or
    /// `connections`.
    pub key: String,
    /// The SYS-60 reference; `daemon` for the daemon, `database` for the connections.
    pub reference: String,
    /// The line as printed, without a newline.
    pub line: String,
    /// The database's text of the `timestamptz`, exact, so that `$1::timestamptz` gives it
    /// back; `None` for `no heartbeat yet` and for the connections.
    pub since: Option<String>,
    /// Whether it waits for an open Inbox item.
    pub waits: bool,
}

/// The result of one look.
#[derive(Debug, Clone)]
pub struct Look {
    /// The database's time of the look, as its text of a `timestamptz`.
    pub at: String,
    /// The same time as a line shows it.
    pub at_shown: String,
    /// Daemon, Inbox items, steps, queue entries, stories, each oldest first, then the
    /// connections.
    pub stuck: Vec<Stuck>,
    /// Whether a deploy excuses the daemon.
    pub deploy_excuses: bool,
}

/// A row of a stuck item, step, queue entry or story: id, reference, what is the matter, the
/// exact `since`, the shown `since`, whether it waits.
type Row = (String, String, String, String, String, bool);

/// The column of `column` as shown on a line, in the zone bound as `$2`.
fn shown(column: &str) -> String {
    format!("to_char({column} at time zone $2, 'YYYY-MM-DD HH24:MI')")
}

/// One line without control characters.
pub(crate) fn line(text: String) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The rows of `sql`, which takes the limit in seconds as `$1` and the zone as `$2`.
async fn rows(
    conn: &mut PgConnection,
    kind: Kind,
    sql: &str,
    limit: Duration,
    zone: &str,
) -> Result<Vec<Stuck>> {
    let rows: Vec<Row> = sqlx::query_as(sql)
        .bind(limit.as_secs_f64())
        .bind(zone)
        .fetch_all(conn)
        .await?;
    let prefix = match kind {
        Kind::Daemon => "daemon",
        Kind::Item => "item",
        Kind::Step => "run",
        Kind::Queue => "queue",
        Kind::Story => "story",
        Kind::Connections => "connections",
    };
    Ok(rows
        .into_iter()
        .map(|(id, reference, what, since, at, waits)| Stuck {
            kind,
            key: format!("{prefix} {id}"),
            line: line(format!("{reference}: {what} since {at}")),
            reference,
            since: Some(since),
            waits,
        })
        .collect())
}

/// Look once, in one read only transaction. Writes nothing and runs no migration.
pub async fn look(conn: &mut PgConnection) -> Result<Look> {
    let mut tx = conn.begin().await?;
    sqlx::query("set transaction isolation level repeatable read, read only")
        .execute(&mut *tx)
        .await?;
    let (at, zone): (String, String) = sqlx::query_as(
        "select now()::text, \
                coalesce((select name from pg_timezone_names where name = $1), 'UTC')",
    )
    .bind(heartbeat::local_zone())
    .fetch_one(&mut *tx)
    .await?;
    let at_shown: String = sqlx::query_scalar(&format!("select {}", shown("$1::timestamptz")))
        .bind(&at)
        .bind(&zone)
        .fetch_one(&mut *tx)
        .await?;
    let mut stuck = vec![];

    let beat: Option<(bool, String, String)> = sqlx::query_as(&format!(
        "select at <= now() - make_interval(secs => $1), at::text, {shown} \
         from daemon_heartbeat where id = 1",
        shown = shown("at")
    ))
    .bind(heartbeat::seconds_from_env("B42_DAEMON_SILENT_S", DAEMON_SILENT).as_secs_f64())
    .bind(&zone)
    .fetch_optional(&mut *tx)
    .await?;
    let silent = match beat {
        None => Some((None, "daemon: no heartbeat yet".to_owned())),
        Some((true, since, at)) => Some((Some(since), format!("daemon: no heartbeat since {at}"))),
        Some((false, ..)) => None,
    };
    let held: bool = sqlx::query_scalar(
        "select exists(select 1 from deploy_hold \
         where id = 1 and since >= now() - make_interval(secs => $1))",
    )
    .bind(DEPLOY_EXCUSES.as_secs_f64())
    .fetch_one(&mut *tx)
    .await?;
    let deploy_excuses = held && silent.is_some();
    if let Some((since, text)) = silent.filter(|_| !deploy_excuses) {
        stuck.push(Stuck {
            kind: Kind::Daemon,
            key: "daemon".to_owned(),
            reference: "daemon".to_owned(),
            line: line(text),
            since,
            waits: false,
        });
    }

    let items = format!(
        "select i.id::text, {reference},i.kind || ' item unanswered', i.created_at::text, {shown}, \
                false \
         from inbox_items i \
         where i.answer is null and i.kind <> 'stuck' \
           and i.created_at <= now() - make_interval(secs => $1) \
         order by i.created_at, i.id",
        reference = refs::of_item("i"),
        shown = shown("i.created_at"),
    );
    stuck.extend(rows(&mut tx, Kind::Item, &items, ITEM_OPEN, &zone).await?);

    let steps = format!(
        "select s.id::text, coalesce({reference}, 'run ' || s.id), s.step || ' step running', \
                s.started_at::text, {shown}, \
                exists(select 1 from inbox_items p where p.kind = 'permission' \
                       and p.answer is null and p.subject = 'run ' || s.id) \
         from step_runs s \
         where s.status = 'running' and s.started_at <= now() - make_interval(secs => $1) \
         order by s.started_at, s.id",
        reference = refs::of_run("s"),
        shown = shown("s.started_at"),
    );
    stuck.extend(rows(&mut tx, Kind::Step, &steps, STEP_RUNNING, &zone).await?);

    // A `queued` entry behind one in flight is not stuck on its own: the queue works one
    // entry at a time. While a run holds the repository, any entry in flight is in front,
    // also a later one (the earlier one was waiting for the owner when it was taken).
    //
    // The pause holds a `queued` entry that waits for no open item (SYS-176): it is not
    // stuck during a pause, nor until the limit has passed since the last resume. The look
    // runs no migration, so `pauses` may not exist yet.
    let pauses: bool = sqlx::query_scalar("select to_regclass('pauses') is not null")
        .fetch_one(&mut *tx)
        .await?;
    let asks = "exists(select 1 from inbox_items a where a.id = q.ask_item_id \
                and a.answer is null)";
    let held_by_pause = if pauses {
        format!(
            "q.state = 'queued' and not {asks} and exists(select 1 from pauses p \
             where p.resumed_at is null or p.resumed_at > now() - make_interval(secs => $1))"
        )
    } else {
        "false".to_owned()
    };
    let entries = format!(
        "select q.id::text, {reference},q.state || ' in the merge queue, unchanged', \
                q.updated_at::text, {shown}, {asks} \
         from queue_entries q \
         where q.state in ('queued', 'updating', 'checking') \
           and q.updated_at <= now() - make_interval(secs => \
               case when q.state = 'checking' and {held} then {ci}::float8 else $1 end) \
           and not (q.state = 'queued' and exists(select 1 from queue_entries f \
               where f.repo_id = q.repo_id and f.state in ('updating', 'checking') \
                 and (f.id < q.id or {held}))) \
           and not ({held_by_pause}) \
         order by q.updated_at, q.id",
        reference = refs::of_queue_entry("q"),
        shown = shown("q.updated_at"),
        held = b42_queue::run_holds("q.repo_id"),
        ci = QUEUE_CI.as_secs(),
    );
    stuck.extend(rows(&mut tx, Kind::Queue, &entries, QUEUE_STILL, &zone).await?);

    // #386: a refused story names why, also while it waits for a slot to be asked again.
    let since = "coalesce(s.refused_since, s.slot_wait_since)";
    let stories = format!(
        "select s.feature_id || '/' || s.story_id, \
                r.name || ' F' || f.issue_number || '.' || coalesce(s.n, s.position + 1), \
                coalesce(s.refusal, 'story waiting for a slot'), {since}::text, {shown}, false \
         from stories s \
         join features f on f.id = s.feature_id \
         join repos r on r.id = f.repo_id \
         where {since} <= now() - make_interval(secs => $1) \
           and f.state in ('planned', 'building') and {NEEDS_RUN} \
         order by {since}, s.feature_id, s.position",
        shown = shown(since),
    );
    stuck.extend(rows(&mut tx, Kind::Story, &stories, SLOT_WAIT, &zone).await?);

    let connections = b42_store::connections::read(&mut tx).await?;
    if connections.high() {
        stuck.push(Stuck {
            kind: Kind::Connections,
            key: "connections".to_owned(),
            reference: "database".to_owned(),
            line: format!(
                "database: {} of {} connections in use",
                connections.used(),
                connections.max
            ),
            since: None,
            waits: false,
        });
    }

    tx.rollback().await?;
    Ok(Look {
        at,
        at_shown,
        stuck,
        deploy_excuses,
    })
}

/// Connect as `connect` says and look once. The connection is returned still open.
pub(crate) async fn read<C>(connect: C) -> Result<(PgConnection, Look)>
where
    C: FnOnce() -> Result<PgConnectOptions> + Send + 'static,
{
    // The Keychain is read by a process that is waited for: off the async thread, so that
    // the budget holds.
    let options = tokio::task::spawn_blocking(connect).await??;
    let mut conn = PgConnection::connect_with(&options)
        .await
        .context("cannot reach the database")?;
    let look = look(&mut conn).await?;
    Ok((conn, look))
}

/// The result of `work`, or an error when it takes longer than [`BUDGET`].
pub(crate) async fn within<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    match tokio::time::timeout(BUDGET, work).await {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!(
            "no answer within {} seconds",
            BUDGET.as_secs()
        )),
    }
}

/// The text of `e` as part of one line.
pub(crate) fn why(e: &anyhow::Error) -> String {
    format!("{e:#}").replace(char::is_control, " ")
}

/// `b42 stuck`: print what is stuck and return the exit code. After a timeout the caller must
/// end the process: the thread that reads the Keychain may still be waiting.
pub async fn command() -> i32 {
    let result = within(async {
        let (conn, look) = read(b42_store::database_options).await?;
        conn.close().await?;
        Ok(look)
    })
    .await;
    match result {
        Ok(look) if look.stuck.is_empty() => {
            println!("nothing is stuck");
            0
        }
        Ok(look) => {
            for thing in &look.stuck {
                println!("{}", thing.line);
            }
            1
        }
        Err(e) => {
            println!("cannot read the database: {}", why(&e));
            1
        }
    }
}
