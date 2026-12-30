//! The DB pane's data (SYS-45): the database in a few lines, what to watch, and the tables with
//! their row counts. Read only; everything comes from Postgres and [`build`] is pure.
//!
//! ## To watch
//!
//! | Line | Source | Warns when |
//! | --- | --- | --- |
//! | runs running | `step_runs.status = 'running'` | the oldest is over 1 h old |
//! | features stuck over 1 h (not final) | `features.updated_at`, state not `planned` or `dropped`, no open inbox item | any |
//! | inbox items open over 24 h | `inbox_items.created_at`, no answer | any |
//! | queue entries failed today | `queue_entries.state = 'failed'` | any |
//! | reruns today | a step run of the same owner and step started more than once | any |
//! | reserved ID blocks | `feature_ids` | never |
//!
//! `features.updated_at` is set on every save of a feature (`b42_feature::store`), so it is the
//! time of its last change. `ASSUMPTION`: "final" is `planned` or `dropped`; the 1 h and 24 h
//! limits are the owner's drawing of 2026-12-24. A feature with an open inbox item waits for the
//! owner, so it is not counted as stuck; the 24 h inbox line covers that.
//!
//! Left out: "runs over 80 % of their token budget". No step run stores a budget (the
//! `step_runs` columns hold tokens used, not a limit).

use crate::model::Key;
use b42_store::connections::Connections;
use b42_store::heartbeat;

/// A feature in one of these states is over; it need not change.
pub const FINAL_FEATURE_STATES: [&str; 2] = ["planned", "dropped"];
/// A running run older than this many seconds is suspect.
pub const RUN_SUSPECT_SECS: f64 = 3600.0;
/// A feature unchanged for this long is stuck.
pub const FEATURE_STUCK_SECS: f64 = 3600.0;
/// An inbox item open this long was missed.
pub const ITEM_OLD_SECS: f64 = 24.0 * 3600.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    pub label: String,
    pub count: i64,
    pub level: Level,
    /// Why the line matters.
    pub why: String,
    /// What it holds now, one entry per line.
    pub holds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub name: String,
    pub rows: i64,
    pub detail: String,
}

/// The loader's findings, before they become lines.
#[derive(Debug, Clone, Default)]
pub struct DbInput {
    pub name: String,
    /// `host:port` of the connection; empty when unknown.
    pub host: String,
    /// Latest applied migration: version and description.
    pub migration: Option<(i64, String)>,
    pub size_bytes: i64,
    /// Seconds since the daemon's last pass; `None` when it never ran.
    pub heartbeat_age: Option<f64>,
    /// Running runs: id and age in seconds, oldest first.
    pub running: Vec<(i64, f64)>,
    /// Unfinished features unchanged over an hour: reference, state, seconds unchanged.
    pub stuck: Vec<(String, String, f64)>,
    /// Open inbox items over 24 h: id, kind, subject, seconds open.
    pub old_items: Vec<(i64, String, String, f64)>,
    /// Queue entries failed today: pull request, detail.
    pub failed: Vec<(i32, String)>,
    /// Owner and step started more than once today: owner reference, step, runs.
    pub reruns: Vec<(String, String, i64)>,
    /// Reserved ID blocks: kind and number of blocks.
    pub id_blocks: Vec<(String, i64)>,
    pub tables: Vec<TableRow>,
    /// The server's connections and who holds them.
    pub connections: Connections,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DbView {
    pub name: String,
    pub host: String,
    pub migration: Option<(i64, String)>,
    pub size_bytes: i64,
    pub heartbeat_age: Option<f64>,
    pub watch: Vec<Watch>,
    pub tables: Vec<TableRow>,
    pub connections: Connections,
}

/// `2 s`, `14 m`, `3 h`, `2 d`.
pub fn fmt_age(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} m", s / 60),
        s if s < 86_400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86_400),
    }
}

/// `761 MB`, `1.2 GB`.
pub fn fmt_size(bytes: i64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.0} MB")
    }
}

fn level(warn: bool) -> Level {
    if warn { Level::Warn } else { Level::Ok }
}

fn none_if_empty(holds: Vec<String>, none: &str) -> Vec<String> {
    if holds.is_empty() {
        vec![none.to_owned()]
    } else {
        holds
    }
}

pub fn build(i: DbInput) -> DbView {
    let mut watch = Vec::new();

    let oldest = i.running.iter().map(|r| r.1).fold(0.0, f64::max);
    watch.push(Watch {
        label: "runs running".into(),
        count: i.running.len() as i64,
        level: level(oldest > RUN_SUSPECT_SECS),
        why: "A run that stays running for hours lost its container or its follower; b42d marks \
              it lost at the next start (ADR-0010)."
            .into(),
        holds: none_if_empty(
            i.running
                .iter()
                .take(4)
                .map(|(id, age)| format!("run {id} · running {}", fmt_age(*age)))
                .collect(),
            "none running",
        ),
    });

    watch.push(Watch {
        label: "features stuck over 1 h (not final)".into(),
        count: i.stuck.len() as i64,
        level: level(!i.stuck.is_empty()),
        why: "A feature that does not move is stuck, or waits for you without an item. One with \
              an open inbox item waits for you and is not counted; the inbox line covers it. Over \
              is planned or dropped; the time is features.updated_at."
            .into(),
        holds: none_if_empty(
            i.stuck
                .iter()
                .take(4)
                .map(|(r, s, age)| format!("{r} · {s} · {}", fmt_age(*age)))
                .collect(),
            "every unfinished feature moved within the hour",
        ),
    });

    watch.push(Watch {
        label: "inbox items open over 24 h".into(),
        count: i.old_items.len() as i64,
        level: level(!i.old_items.is_empty()),
        why: "Old items mean a toast was missed.".into(),
        holds: none_if_empty(
            i.old_items
                .iter()
                .take(4)
                .map(|(id, kind, subject, age)| {
                    format!("item {id} · {kind} · {subject} · {}", fmt_age(*age))
                })
                .collect(),
            "no item is open over a day",
        ),
    });

    watch.push(Watch {
        label: "queue entries failed today".into(),
        count: i.failed.len() as i64,
        level: level(!i.failed.is_empty()),
        why: "Each failure costs a rerun or a Rebase; a second one on the same PR raises an \
              exception."
            .into(),
        holds: none_if_empty(
            i.failed
                .iter()
                .take(4)
                .map(|(pr, d)| {
                    if d.is_empty() {
                        format!("PR #{pr}")
                    } else {
                        format!("PR #{pr} · {d}")
                    }
                })
                .collect(),
            "no failure today",
        ),
    });

    let extra: i64 = i.reruns.iter().map(|r| r.2 - 1).sum();
    watch.push(Watch {
        label: "reruns today".into(),
        count: extra,
        level: level(extra > 0),
        why: "A rerun is spend without new output; each needs new input (SYS-9).".into(),
        holds: none_if_empty(
            i.reruns
                .iter()
                .take(4)
                .map(|(owner, step, n)| format!("{owner} · {step} ran {n}x"))
                .collect(),
            "no step ran twice for the same item",
        ),
    });

    let blocks: i64 = i.id_blocks.iter().map(|b| b.1).sum();
    watch.push(Watch {
        label: "reserved ID blocks".into(),
        count: blocks,
        level: Level::Ok,
        why: "Each feature takes a block of StR, SYS and ADR numbers; blocks never overlap.".into(),
        holds: none_if_empty(
            vec![
                i.id_blocks
                    .iter()
                    .map(|(k, n)| format!("{k} {n}"))
                    .collect::<Vec<_>>()
                    .join(" · "),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect(),
            "no block reserved",
        ),
    });

    DbView {
        name: i.name,
        host: i.host,
        migration: i.migration,
        size_bytes: i.size_bytes,
        heartbeat_age: i.heartbeat_age,
        watch,
        tables: i.tables,
        connections: i.connections,
    }
}

impl DbView {
    /// The daemon's heartbeat is fresh (it passes every [`heartbeat::PASS_EVERY`]).
    pub fn heartbeat_fresh(&self) -> bool {
        self.heartbeat_age.is_some_and(heartbeat::is_fresh)
    }
}

/// The pane: the data and the selected line of "to watch".
#[derive(Debug, Clone, Default)]
pub struct DbApp {
    pub view: DbView,
    pub selected: usize,
    pub message: Option<String>,
}

impl DbApp {
    pub fn new(view: DbView) -> DbApp {
        DbApp {
            view,
            ..Default::default()
        }
    }

    pub fn current(&self) -> Option<&Watch> {
        self.view.watch.get(self.selected)
    }

    pub fn set_data(&mut self, view: DbView) {
        let label = self.current().map(|w| w.label.clone());
        self.view = view;
        self.message = None;
        if let Some(at) = label.and_then(|l| self.view.watch.iter().position(|w| w.label == l)) {
            self.selected = at;
        }
        self.selected = self.selected.min(self.view.watch.len().saturating_sub(1));
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => {
                self.selected = (self.selected + 1).min(self.view.watch.len().saturating_sub(1))
            }
            Key::Up => self.selected = self.selected.saturating_sub(1),
            _ => {}
        }
        false
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::demo;

    fn watch<'a>(v: &'a DbView, label: &str) -> &'a Watch {
        v.watch.iter().find(|w| w.label.starts_with(label)).unwrap()
    }

    #[test]
    fn sys45_an_empty_database_watches_six_lines_all_ok() {
        let v = build(DbInput::default());
        assert_eq!(v.watch.len(), 6);
        assert!(v.watch.iter().all(|w| w.level == Level::Ok && w.count == 0));
        assert!(
            !v.watch.iter().any(|w| w.label.contains("budget")),
            "no step run stores a token budget"
        );
    }

    #[test]
    fn sys45_a_run_warns_only_when_it_has_run_for_over_an_hour() {
        let mut i = DbInput::default();
        i.running = vec![(35, 120.0)];
        let v = build(i.clone());
        assert_eq!(
            (watch(&v, "runs").count, watch(&v, "runs").level),
            (1, Level::Ok)
        );
        i.running = vec![(30, 7300.0), (35, 120.0)];
        let v = build(i);
        assert_eq!(watch(&v, "runs").level, Level::Warn);
        assert_eq!(watch(&v, "runs").holds[0], "run 30 · running 2 h");
    }

    #[test]
    fn sys45_stuck_features_old_items_and_failed_entries_warn_with_their_lines() {
        let mut i = DbInput::default();
        i.stuck = vec![("demo F21".into(), "shaped".into(), 5400.0)];
        i.old_items = vec![(7, "intent".into(), "demo F21".into(), 90_000.0)];
        i.failed = vec![(31, "conflict with main".into())];
        let v = build(i);
        for (label, line) in [
            ("features", "demo F21 · shaped · 1 h"),
            ("inbox", "item 7 · intent · demo F21 · 1 d"),
            ("queue", "PR #31 · conflict with main"),
        ] {
            let w = watch(&v, label);
            assert_eq!((w.count, w.level), (1, Level::Warn), "{label}");
            assert_eq!(w.holds, [line]);
        }
    }

    #[test]
    fn sys45_reruns_count_the_runs_after_the_first_of_each_owner_and_step() {
        let mut i = DbInput::default();
        i.reruns = vec![
            ("demo F28".into(), "shape".into(), 3),
            ("demo F30".into(), "cut".into(), 2),
        ];
        let v = build(i);
        let w = watch(&v, "reruns");
        assert_eq!((w.count, w.level), (3, Level::Warn));
        assert_eq!(w.holds[0], "demo F28 · shape ran 3x");
    }

    #[test]
    fn sys45_id_blocks_are_listed_by_kind_and_never_warn() {
        let mut i = DbInput::default();
        i.id_blocks = vec![("StR".into(), 4), ("SYS".into(), 4), ("ADR".into(), 4)];
        let v = build(i);
        let w = watch(&v, "reserved");
        assert_eq!((w.count, w.level), (12, Level::Ok));
        assert_eq!(w.holds, ["StR 4 · SYS 4 · ADR 4"]);
    }

    #[test]
    fn sys45_ages_and_sizes_read_short() {
        assert_eq!(fmt_age(2.0), "2 s");
        assert_eq!(fmt_age(840.0), "14 m");
        assert_eq!(fmt_size(761 * 1024 * 1024), "761 MB");
        assert_eq!(fmt_size(1288490189), "1.2 GB");
    }

    #[test]
    fn sys45_j_k_select_a_line_and_a_reload_keeps_it() {
        let mut app = DbApp::new(demo::db());
        app.key(Key::Down);
        app.key(Key::Down);
        let label = app.current().unwrap().label.clone();
        assert_eq!(app.selected, 2);
        for _ in 0..20 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, app.view.watch.len() - 1);
        app.key(Key::Up);
        app.set_data(demo::db());
        assert_eq!(app.selected, app.view.watch.len() - 2);
        app.selected = 2;
        app.set_data(demo::db());
        assert_eq!(app.current().unwrap().label, label);
        assert!(app.key(Key::Quit));
    }
}
