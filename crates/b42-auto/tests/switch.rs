//! F179 story `switch`: switch auto mode on and off, ending by itself.
//!
//! The Test step of a new crate may give it no dependencies, so this file uses `std` only:
//! it makes its own private schema with `psql` and drives the blocking `Switch` handle.

use b42_auto::switch::{State, Switch};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn psql(url: &str, args: &[&str]) -> String {
    let out = Command::new("psql")
        .args(["-X", "-q", "-A", "-t", "-v", "ON_ERROR_STOP=1", "-d", url])
        .args(args)
        .output()
        .expect("run psql");
    assert!(
        out.status.success(),
        "psql {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A migrated schema of its own, dropped with the value.
struct Schema {
    base: String,
    name: String,
}

impl Schema {
    fn create() -> Schema {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var("B42_TEST_DATABASE_URL")
            .expect("B42_TEST_DATABASE_URL must point at a Postgres test database");
        assert!(
            std::env::var("B42_DATABASE_URL").ok().as_ref() != Some(&base),
            "refusing to run tests in the live database"
        );
        let live = psql(
            &base,
            &[
                "-c",
                "select to_regclass('public._sqlx_migrations') is not null \
                 or to_regclass('public.repos') is not null",
            ],
        );
        assert_eq!(live, "f", "refusing to run tests in a live database");
        let name = format!(
            "t_auto_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        );
        psql(&base, &["-c", &format!("create schema {name}")]);
        let db = Schema { base, name };

        let mut migrations: Vec<String> =
            std::fs::read_dir(root().join("crates/b42-store/migrations"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "sql"))
                .map(|p| p.to_str().unwrap().to_owned())
                .collect();
        migrations.sort();
        let args: Vec<&str> = migrations.iter().flat_map(|m| ["-f", m.as_str()]).collect();
        psql(&db.url(), &args);
        db
    }

    fn url_with_path(&self, search_path: &str) -> String {
        let sep = if self.base.contains('?') { '&' } else { '?' };
        format!("{}{sep}options=-csearch_path%3D{search_path}", self.base)
    }

    fn url(&self) -> String {
        self.url_with_path(&self.name)
    }

    fn switch(&self) -> Switch {
        Switch::open(&self.url()).unwrap()
    }

    fn sql(&self, sql: &str) -> String {
        psql(&self.url(), &["-c", sql])
    }

    /// The database's clock, in seconds since 1970.
    fn now(&self) -> f64 {
        self.sql("select extract(epoch from pg_catalog.now())")
            .parse()
            .unwrap()
    }
}

impl Drop for Schema {
    fn drop(&mut self) {
        psql(
            &self.base,
            &[
                "-c",
                &format!("drop schema if exists {} cascade", self.name),
            ],
        );
    }
}

fn secs(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

fn state(switch: &Switch) -> State {
    switch.state().unwrap().expect("auto mode has a state")
}

/// `ends_at` is `lasting` after a moment between `before` and `after`, on the database's clock.
fn assert_ends(state: &State, lasting: Duration, before: f64, after: f64) {
    let from = secs(state.ends_at) - lasting.as_secs_f64();
    assert!(
        from >= before - 0.01 && from <= after + 0.01,
        "{state:?} does not end {lasting:?} after a time in {before}..{after}"
    );
}

#[test]
fn f179_switching_on_for_a_time_shows_on_since_end_and_period() {
    let db = Schema::create();
    let switch = db.switch();
    assert!(!switch.is_on().unwrap());
    assert_eq!(switch.state().unwrap(), None);

    let before = db.now();
    switch.on(Some(8 * HOUR)).unwrap();
    let after = db.now();

    assert!(switch.is_on().unwrap());
    let s = state(&switch);
    assert!(
        secs(s.on_since) >= before - 0.01 && secs(s.on_since) <= after + 0.01,
        "{s:?} is not on since a time in {before}..{after}"
    );
    assert_ends(&s, 8 * HOUR, before, after);
    let stored = db.sql(
        "select count(*), min(period), min(extract(epoch from on_since)), \
         min(extract(epoch from ends_at)), bool_and(switched_off_at is null) from auto_mode",
    );
    let stored: Vec<&str> = stored.split('|').collect();
    assert_eq!(stored[0], "1");
    assert_eq!(stored[1], s.period.to_string());
    assert!((stored[2].parse::<f64>().unwrap() - secs(s.on_since)).abs() < 0.01);
    assert!((stored[3].parse::<f64>().unwrap() - secs(s.ends_at)).abs() < 0.01);
    assert_eq!(stored[4], "t");
}

#[test]
fn f179_switching_on_without_a_time_is_refused() {
    let db = Schema::create();
    let switch = db.switch();

    assert!(switch.on(None).is_err());
    assert!(!switch.is_on().unwrap());
    assert_eq!(switch.state().unwrap(), None);
    assert_eq!(db.sql("select count(*) from auto_mode"), "0");

    switch.on(Some(HOUR)).unwrap();
    let s = state(&switch);
    assert!(switch.on(None).is_err());
    assert!(switch.is_on().unwrap());
    assert_eq!(state(&switch), s);
}

#[test]
fn f179_switching_off_ends_auto_mode_for_everyone() {
    let db = Schema::create();
    let switch = db.switch();
    let other = db.switch();
    switch.on(Some(HOUR)).unwrap();
    assert!(other.is_on().unwrap(), "one switch for all");

    other.off().unwrap();

    assert!(!switch.is_on().unwrap());
    assert!(!other.is_on().unwrap());
    assert_eq!(
        db.sql("select count(*) from auto_mode where switched_off_at is not null"),
        "1"
    );
}

#[test]
fn f179_auto_mode_ends_by_itself_when_the_time_runs_out() {
    let db = Schema::create();
    let switch = db.switch();
    switch.on(Some(Duration::from_secs(3))).unwrap();
    assert!(switch.is_on().unwrap());

    sleep(Duration::from_secs(4));

    assert!(!switch.is_on().unwrap());
    assert!(!db.switch().is_on().unwrap());
}

#[test]
fn f179_switching_on_while_on_keeps_the_period_and_moves_the_end() {
    let db = Schema::create();
    let switch = db.switch();
    switch.on(Some(HOUR)).unwrap();
    let first = state(&switch);

    // Later, and then sooner: the new time counts from now.
    for lasting in [8 * HOUR, 10 * MINUTE] {
        let before = db.now();
        switch.on(Some(lasting)).unwrap();
        let after = db.now();

        assert!(switch.is_on().unwrap());
        let moved = state(&switch);
        assert_eq!(moved.period, first.period);
        assert_eq!(moved.on_since, first.on_since);
        assert_ends(&moved, lasting, before, after);
        assert_eq!(db.sql("select count(*) from auto_mode"), "1");
    }
}

#[test]
fn f179_switching_on_after_off_or_the_end_starts_a_new_period() {
    let db = Schema::create();
    let switch = db.switch();
    switch.on(Some(HOUR)).unwrap();
    let first = state(&switch);

    switch.off().unwrap();
    switch.on(Some(HOUR)).unwrap();

    assert!(switch.is_on().unwrap());
    let second = state(&switch);
    assert!(second.period > first.period, "{first:?} {second:?}");
    assert!(second.on_since > first.on_since, "{first:?} {second:?}");

    db.sql("update auto_mode set ends_at = now()");
    assert!(!switch.is_on().unwrap());
    switch.on(Some(HOUR)).unwrap();

    assert!(switch.is_on().unwrap());
    let third = state(&switch);
    assert!(third.period > second.period, "{second:?} {third:?}");
    assert!(third.on_since > second.on_since, "{second:?} {third:?}");
}

#[test]
fn f179_is_it_on_goes_by_the_databases_clock() {
    let db = Schema::create();
    // A database whose clock is two days ahead of this machine's: these functions of the
    // schema are found before those of `pg_catalog`.
    for f in [
        "now",
        "transaction_timestamp",
        "statement_timestamp",
        "clock_timestamp",
    ] {
        db.sql(&format!(
            "create function {}.{f}() returns timestamptz language sql volatile \
             as $$ select pg_catalog.{f}() + interval '2 days' $$",
            db.name
        ));
    }
    let switch = Switch::open(&db.url_with_path(&format!("{}%2Cpg_catalog", db.name))).unwrap();
    let ahead = (48 * HOUR).as_secs_f64();

    let before = db.now() + ahead;
    switch.on(Some(HOUR)).unwrap();
    let after = db.now() + ahead;

    assert!(switch.is_on().unwrap());
    assert_ends(&state(&switch), HOUR, before, after);

    // Still to come by this machine's clock, past by the database's.
    db.sql("update auto_mode set ends_at = pg_catalog.now() + interval '1 day'");
    assert!(!switch.is_on().unwrap());
}

#[test]
fn f179_the_crate_declares_the_modules_of_the_later_stories() {
    let lib = read("crates/b42-auto/src/lib.rs");
    for module in ["switch", "classify", "rules", "decide", "review", "undo"] {
        let declared = lib.lines().map(str::trim).any(|l| {
            let l = l.strip_prefix("pub ").unwrap_or(l);
            l == format!("mod {module};") || l.starts_with(&format!("mod {module} {{"))
        });
        assert!(declared, "lib.rs does not declare `{module}`");
    }
}

/// The keys of the `[dependencies]` table of a crate's manifest.
fn dependencies(krate: &str) -> Vec<String> {
    read(&format!("crates/{krate}/Cargo.toml"))
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "[dependencies]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split(['.', ' ', '=']).next().unwrap().to_owned())
        .collect()
}

#[test]
fn f179_the_crates_that_use_auto_mode_depend_on_it_without_a_cycle() {
    let own = dependencies("b42-auto");
    for needed in ["b42-store", "b42-inbox"] {
        assert!(own.iter().any(|d| d == needed), "b42-auto needs {needed}");
    }
    for d in own.iter().filter(|d| d.starts_with("b42")) {
        assert!(d == "b42-store" || d == "b42-inbox", "b42-auto uses {d}");
    }
    for user in [
        "b42",
        "b42-acceptance",
        "b42-board",
        "b42-bug",
        "b42-feature",
        "b42-queue",
        "b42-wire",
        "b42d",
    ] {
        assert!(
            dependencies(user).iter().any(|d| d == "b42-auto"),
            "{user} does not depend on b42-auto"
        );
    }
    for lane in ["b42-bug", "b42-feature"] {
        assert!(
            dependencies(lane).iter().any(|d| d == "b42-inbox"),
            "{lane} does not depend on b42-inbox"
        );
    }
}

#[test]
fn f179_a_change_to_the_auto_crate_is_a_protected_path() {
    let policy = read("bureau42.toml");
    let ask: Vec<&str> = policy
        .lines()
        .map(str::trim)
        .skip_while(|l| !l.starts_with("ask = ["))
        .take_while(|l| *l != "]")
        .collect();
    assert!(
        ask.iter()
            .any(|l| l.starts_with("\"crates/b42-auto/**\"")
                || l.contains(" \"crates/b42-auto/**\"")),
        "`crates/b42-auto/**` is not in `ask`"
    );
}
