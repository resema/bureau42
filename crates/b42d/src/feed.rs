//! The daemon pane (beside `cli` on the runs tab): what b42d is doing, in plain words.
//!
//! A `now` line stays on the first row of the pane, amber. Under it the log scrolls, oldest
//! first, one line per event: `HH:MM:SS` then what happened and why. The feed only reads the
//! database (runs, inbox items, queue entries) and says what changed since its last look; it
//! never acts. On a terminal the first row is kept out of the scrolling region; piped, it prints
//! plain lines and a `now  ...` line when that text changes.

use sqlx::{PgPool, Row};
use std::collections::{HashMap, HashSet};
use std::io::{IsTerminal, Write};
use std::time::Duration;

/// How often the feed looks at the database.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// A `pass:` line is written every this many looks (30 s, as the loops of the daemon pass).
const LOOKS_PER_PASS: u32 = 6;
/// Amber `#E0AF68`, the colour of the `now` line in the design.
const AMBER: &str = "\x1b[38;2;224;175;104m";
const RESET: &str = "\x1b[0m";

pub struct RunRow {
    pub id: i64,
    pub step: String,
    pub reference: String,
    pub status: String,
    pub started: String,
    pub ended: Option<String>,
    pub exit_reason: Option<String>,
}

pub struct ItemRow {
    pub id: i64,
    pub kind: String,
    pub reference: String,
    pub title: String,
    pub created: String,
}

pub struct QueueRow {
    pub id: i64,
    pub pr: i32,
    pub state: String,
    pub detail: String,
    pub at: String,
}

/// What the database shows at one look. Times are `HH:MM:SS` in the host's time zone.
pub struct Snapshot {
    pub at: String,
    pub next_pass: String,
    pub runs: Vec<RunRow>,
    pub items: Vec<ItemRow>,
    pub queue: Vec<QueueRow>,
}

/// Why a step runs, in the words of the pane. ASSUMPTION: the wording of every step but
/// `shape` and `fix` (the design's own examples) is ours and not confirmed by the owner.
fn why(step: &str) -> &'static str {
    match step {
        "shape" => "drafting the intent",
        "design" => "writing the design",
        "cut" => "cutting the stories",
        "rebase" => "rebasing the branch",
        "reproduce" => "writing the red test",
        "fix" => "making the red test pass",
        "check" => "checking the design",
        "test" => "writing the story tests",
        "build" => "building the story",
        "resolve" => "resolving a conflict",
        "accept" => "writing the acceptance tests",
        _ => "working",
    }
}

fn ask_label(kind: &str) -> &str {
    match kind {
        "intent" => "T1",
        "cut" => "T2",
        other => other,
    }
}

#[derive(Default)]
pub struct Feed {
    seeded: bool,
    runs: HashMap<i64, String>,
    items: HashSet<i64>,
    queue: HashMap<i64, String>,
    started_since_pass: bool,
}

impl Feed {
    /// The log lines (`HH:MM:SS text`) for what changed since the last look, oldest first. The
    /// first look only learns the state: history is not replayed. `pass` adds the `pass:` line.
    pub fn observe(&mut self, snap: &Snapshot, pass: bool) -> Vec<String> {
        let mut out = Vec::new();
        let seeded = std::mem::replace(&mut self.seeded, true);
        let mut say = |at: &str, text: String| {
            if seeded {
                out.push(format!("{at} {text}"));
            }
        };
        let mut runs: Vec<&RunRow> = snap.runs.iter().collect();
        runs.sort_by_key(|r| r.id);
        for r in runs {
            let what = format!("{} {}", r.step, r.reference);
            let before = self.runs.get(&r.id).map(String::as_str);
            if before.is_none() {
                self.started_since_pass = true;
                say(
                    &r.started,
                    format!("run {} started: {what}, {}", r.id, why(&r.step)),
                );
            }
            if r.status != "running" && before != Some(r.status.as_str()) {
                let at = r.ended.as_deref().unwrap_or(&snap.at);
                if r.status == "succeeded" {
                    say(at, format!("run {} done: {what} ok", r.id));
                } else {
                    let reason = r.exit_reason.as_deref().unwrap_or("no reason recorded");
                    say(at, format!("run {} failed: {what} ({reason})", r.id));
                }
            }
            self.runs.insert(r.id, r.status.clone());
        }
        let mut asked = false;
        for i in &snap.items {
            if self.items.insert(i.id) {
                asked = true;
                let text = if i.kind == "exception" {
                    format!("{} stopped: {}, asked you (Inbox)", i.reference, i.title)
                } else {
                    format!(
                        "asked you: {} for {} (Inbox)",
                        ask_label(&i.kind),
                        i.reference
                    )
                };
                say(&i.created, text);
            }
        }
        if asked {
            say(&snap.at, format!("inbox: {} need you", snap.items.len()));
        }
        for q in &snap.queue {
            if self.queue.get(&q.id) != Some(&q.state) {
                let pr = q.pr;
                let text = match q.state.as_str() {
                    "queued" => format!("queue: PR #{pr} is queued"),
                    "updating" => format!("queue: PR #{pr} is brought up to date with main"),
                    "checking" => format!("queue: PR #{pr} waits for CI on main"),
                    "merged" => format!("queue: PR #{pr} merged"),
                    "cancelled" => format!("queue: PR #{pr} cancelled"),
                    _ if q.detail.is_empty() => format!("queue: PR #{pr} failed"),
                    _ => format!("queue: PR #{pr} failed: {}", q.detail),
                };
                say(&q.at, text);
                self.queue.insert(q.id, q.state.clone());
            }
        }
        if pass {
            let busy = snap.runs.iter().filter(|r| r.status == "running").count();
            let more = if std::mem::take(&mut self.started_since_pass) {
                "nothing else"
            } else {
                "nothing new"
            };
            let tail = match busy {
                0 => String::new(),
                1 => ", 1 run busy".into(),
                n => format!(", {n} runs busy"),
            };
            say(&snap.at, format!("pass: {more} to start{tail}"));
        }
        out
    }
}

/// The `now` line: what the daemon is doing at this moment. A running step comes first, then
/// the merge queue, else idle.
pub fn now(snap: &Snapshot) -> String {
    let running: Vec<&RunRow> = snap.runs.iter().filter(|r| r.status == "running").collect();
    if let Some(r) = running.iter().max_by_key(|r| r.id) {
        let more = match running.len() - 1 {
            0 => String::new(),
            1 => " (+1 more run)".into(),
            n => format!(" (+{n} more runs)"),
        };
        return format!("run {} working: {} {}{more}", r.id, r.step, r.reference);
    }
    let open = |state: &str| snap.queue.iter().find(|q| q.state == state);
    if let Some(q) = open("checking") {
        return format!("waiting for CI on main before PR #{} merges (queue)", q.pr);
    }
    if let Some(q) = open("updating") {
        return format!("bringing PR #{} up to date with main (queue)", q.pr);
    }
    if let Some(q) = open("queued") {
        return format!("PR #{} is next in the queue", q.pr);
    }
    format!("idle, next pass {}", snap.next_pass)
}

const CLOCK: &str = "'HH24:MI:SS'";

/// Read what the feed needs. Reads only.
pub async fn snapshot(pool: &PgPool) -> anyhow::Result<Snapshot> {
    let zone = b42_store::heartbeat::local_zone();
    let at = |col: &str| {
        format!(
            "to_char(({col}) at time zone coalesce((select name from pg_timezone_names \
             where name = $1), 'UTC'), {CLOCK})"
        )
    };
    let (now_at, next_at) = (at("now()"), at("now() + interval '30 seconds'"));
    let (now, next_pass): (String, String) = sqlx::query_as(&format!("select {now_at}, {next_at}"))
        .bind(&zone)
        .fetch_one(pool)
        .await?;
    let runs = sqlx::query(&format!(
        "select s.id, s.step, s.status, s.exit_reason, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number, \
                         '') as reference, \
                {} as started, {} as ended \
         from step_runs s \
         left join bugs b on b.id = s.bug_id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.id = s.feature_id \
         left join repos rf on rf.id = f.repo_id \
         where s.status = 'running' or s.ended_at > now() - interval '10 minutes' \
         order by s.id",
        at("s.started_at"),
        at("s.ended_at"),
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let items = sqlx::query(&format!(
        "select i.id, i.kind, i.title, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number, \
                         i.subject) as reference, {} as created \
         from inbox_items i \
         left join bugs b on b.inbox_item_id = i.id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.inbox_item_id = i.id \
         left join repos rf on rf.id = f.repo_id \
         where i.answer is null order by i.id",
        at("i.created_at"),
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let queue = sqlx::query(&format!(
        "select id, pr_number, state, detail, {} as at from queue_entries \
         where state in ('queued', 'updating', 'checking') \
            or updated_at > now() - interval '10 minutes' order by id",
        at("updated_at"),
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    Ok(Snapshot {
        at: now,
        next_pass,
        runs: runs
            .iter()
            .map(|r| {
                Ok(RunRow {
                    id: r.try_get("id")?,
                    step: r.try_get("step")?,
                    reference: r.try_get("reference")?,
                    status: r.try_get("status")?,
                    started: r.try_get("started")?,
                    ended: r.try_get("ended")?,
                    exit_reason: r.try_get("exit_reason")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
        items: items
            .iter()
            .map(|r| {
                Ok(ItemRow {
                    id: r.try_get("id")?,
                    kind: r.try_get("kind")?,
                    reference: r.try_get("reference")?,
                    title: r.try_get("title")?,
                    created: r.try_get("created")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
        queue: queue
            .iter()
            .map(|r| {
                Ok(QueueRow {
                    id: r.try_get("id")?,
                    pr: r.try_get("pr_number")?,
                    state: r.try_get("state")?,
                    detail: r.try_get("detail")?,
                    at: r.try_get("at")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
    })
}

/// Where the feed writes: the pane's terminal, or a pipe.
struct Screen {
    tty: bool,
    last_now: String,
}

impl Screen {
    fn new() -> Screen {
        let tty = std::io::stdout().is_terminal();
        if tty {
            // Clear, and start the log on the second row.
            print!("\x1b[2J\x1b[2;1H");
        }
        Screen {
            tty,
            last_now: String::new(),
        }
    }

    fn show(&mut self, now: &str, lines: &[String]) {
        let mut out = std::io::stdout().lock();
        if self.tty {
            let rows = ratatui::crossterm::terminal::size()
                .map_or(24, |(_, h)| h)
                .max(3);
            // Save the cursor, keep row 1 out of the scrolling region (set again on every
            // look, so a resized pane follows), draw the `now` line, put the cursor back.
            let _ = write!(
                out,
                "\x1b7\x1b[2;{rows}r\x1b[1;1H\x1b[2K{AMBER}now  {now}{RESET}\x1b8"
            );
        } else if self.last_now != now {
            let _ = writeln!(out, "now  {now}");
        }
        self.last_now = now.into();
        for l in lines {
            let _ = writeln!(out, "{l}");
        }
        let _ = out.flush();
    }
}

/// Look at the database every few seconds and write what changed. Never ends; a failing look is
/// said once per kind of failure.
pub async fn run(pool: PgPool) {
    let mut feed = Feed::default();
    let mut screen = Screen::new();
    let mut looks = 0u32;
    let mut failed = String::new();
    loop {
        match snapshot(&pool).await {
            Ok(snap) => {
                failed.clear();
                looks += 1;
                let pass = looks.is_multiple_of(LOOKS_PER_PASS);
                let lines = feed.observe(&snap, pass);
                screen.show(&now(&snap), &lines);
            }
            Err(e) => {
                let msg = format!("{e:#}");
                if msg != failed {
                    screen.show("cannot read the database", &[format!("b42d: feed: {msg}")]);
                    failed = msg;
                }
            }
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: i64, step: &str, reference: &str, status: &str) -> RunRow {
        RunRow {
            id,
            step: step.into(),
            reference: reference.into(),
            status: status.into(),
            started: "18:29:41".into(),
            ended: (status != "running").then(|| "18:25:00".into()),
            exit_reason: None,
        }
    }

    fn snap(runs: Vec<RunRow>) -> Snapshot {
        Snapshot {
            at: "18:29:40".into(),
            next_pass: "18:30:10".into(),
            runs,
            items: vec![],
            queue: vec![],
        }
    }

    fn queue(state: &str) -> QueueRow {
        QueueRow {
            id: 1,
            pr: 19,
            state: state.into(),
            detail: String::new(),
            at: "18:28:40".into(),
        }
    }

    #[test]
    fn the_now_line_says_what_runs_then_the_queue_then_idle() {
        let mut s = snap(vec![run(35, "shape", "demo#23", "running")]);
        assert_eq!(now(&s), "run 35 working: shape demo#23");
        s.runs.push(run(34, "fix", "demo#17", "running"));
        assert_eq!(now(&s), "run 35 working: shape demo#23 (+1 more run)");
        s.runs.clear();
        s.queue.push(queue("checking"));
        assert_eq!(
            now(&s),
            "waiting for CI on main before PR #19 merges (queue)"
        );
        s.queue.clear();
        assert_eq!(now(&s), "idle, next pass 18:30:10");
    }

    #[test]
    fn the_first_look_learns_the_state_and_writes_nothing() {
        let mut f = Feed::default();
        let s = snap(vec![run(34, "fix", "demo#17", "running")]);
        assert!(f.observe(&s, false).is_empty());
        assert!(f.observe(&s, false).is_empty());
    }

    #[test]
    fn a_run_that_starts_and_ends_is_told_in_plain_words() {
        let mut f = Feed::default();
        f.observe(&snap(vec![]), false);
        let lines = f.observe(&snap(vec![run(35, "shape", "demo#23", "running")]), false);
        assert_eq!(
            lines,
            ["18:29:41 run 35 started: shape demo#23, drafting the intent"]
        );
        let lines = f.observe(&snap(vec![run(35, "shape", "demo#23", "succeeded")]), false);
        assert_eq!(lines, ["18:25:00 run 35 done: shape demo#23 ok"]);
        let mut bad = run(36, "fix", "demo#16", "failed");
        bad.exit_reason = Some("lost".into());
        let lines = f.observe(&snap(vec![bad]), false);
        assert!(lines.contains(&"18:25:00 run 36 failed: fix demo#16 (lost)".to_string()));
    }

    #[test]
    fn a_pass_says_what_it_started_and_how_many_runs_are_busy() {
        let mut f = Feed::default();
        f.observe(&snap(vec![]), false);
        assert_eq!(
            f.observe(&snap(vec![]), true),
            ["18:29:40 pass: nothing new to start"]
        );
        let busy = || {
            snap(vec![
                run(34, "fix", "demo#17", "running"),
                run(35, "shape", "demo#23", "running"),
            ])
        };
        let lines = f.observe(&busy(), true);
        assert_eq!(
            lines.last().unwrap(),
            "18:29:40 pass: nothing else to start, 2 runs busy"
        );
        assert_eq!(
            f.observe(&busy(), true),
            ["18:29:40 pass: nothing new to start, 2 runs busy"]
        );
    }

    #[test]
    fn a_new_inbox_item_says_who_is_asked_and_how_many_wait() {
        let mut f = Feed::default();
        f.observe(&snap(vec![]), false);
        let mut s = snap(vec![]);
        let item = |id, kind: &str, reference: &str, title: &str| ItemRow {
            id,
            kind: kind.into(),
            reference: reference.into(),
            title: title.into(),
            created: "18:29:41".into(),
        };
        s.items.push(item(21, "intent", "demo#21", "Gift wrapping"));
        s.items
            .push(item(16, "exception", "demo#16", "Build rejected"));
        assert_eq!(
            f.observe(&s, false),
            [
                "18:29:41 asked you: T1 for demo#21 (Inbox)",
                "18:29:41 demo#16 stopped: Build rejected, asked you (Inbox)",
                "18:29:40 inbox: 2 need you",
            ]
        );
        assert!(f.observe(&s, false).is_empty());
    }

    #[test]
    fn a_queue_entry_is_told_when_its_state_changes() {
        let mut f = Feed::default();
        f.observe(&snap(vec![]), false);
        let mut s = snap(vec![]);
        s.queue.push(queue("checking"));
        assert_eq!(
            f.observe(&s, false),
            ["18:28:40 queue: PR #19 waits for CI on main"]
        );
        assert!(f.observe(&s, false).is_empty());
        s.queue[0].state = "failed".into();
        s.queue[0].detail = "CI red".into();
        assert_eq!(
            f.observe(&s, false),
            ["18:28:40 queue: PR #19 failed: CI red"]
        );
    }

    /// The queries run against the real schema (a private one) and see a running bug step, an
    /// open exception and a queue entry.
    #[tokio::test]
    async fn the_snapshot_reads_runs_items_and_the_queue() {
        use sqlx::{Executor, postgres::PgPoolOptions};
        let Ok(base) = std::env::var("B42_TEST_DATABASE_URL") else {
            return;
        };
        let schema = format!("t_feed_{}", std::process::id());
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&base)
            .await
            .unwrap();
        admin
            .execute(format!("create schema {schema}").as_str())
            .await
            .unwrap();
        let url = format!("{base}?options=-csearch_path%3D{schema}");
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        for sql in [
            "insert into repos (name, github) values ('demo', 'o/demo')",
            "insert into bugs (repo_id, issue_number, title, state) select id, 17, 'b', 'red' from repos",
            "insert into step_runs (bug_id, step, input_hash, status) select id, 'fix', 'h', 'running' from bugs",
            "insert into inbox_items (kind, subject, title, options) values ('exception', 's', 'Build rejected', '{retry,drop}')",
            "insert into queue_entries (repo_id, pr_number, branch, state) select id, 19, 'x', 'checking' from repos",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let s = snapshot(&pool).await.unwrap();
        assert_eq!(now(&s), "run 1 working: fix demo#17");
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.queue[0].pr, 19);
        assert_eq!(s.at.len(), 8, "{}", s.at);
        pool.close().await;
        admin
            .execute(format!("drop schema {schema} cascade").as_str())
            .await
            .unwrap();
    }
}
