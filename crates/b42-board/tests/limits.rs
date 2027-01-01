//! #190, story board-limits: the board shows Claude's plan window and the Codex spend against
//! its budgets, and marks which limit makes work wait.
//!
//! The tests read the drawn frame with runs of spaces and line breaks taken as one space and
//! `23 %` as `23%`, so the layout is free. A mark (`runs wait`, as in the cost pane) belongs to
//! the limit whose figure was drawn last before it.

mod common;

use b42_board::db::load_board;
use b42_board::model::App;
use b42_board::render::frame_text;
use common::TestDb;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicU32, Ordering},
};

const WIDE: u16 = 100;
const NARROW: u16 = 40;
const MARK: &str = "runs wait";

/// One settings file per test program; the tests take turns.
static SETTINGS_TURN: Mutex<()> = Mutex::new(());

struct Config {
    file: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Config {
    /// Wait for the turn and write `text` as the settings file.
    fn with(text: &str) -> Config {
        let turn = SETTINGS_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("b42-board-limits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        // Only the test that has the turn writes it; the file is the same every time.
        unsafe { std::env::set_var(b42_store::settings::FILE_ENV, &file) };
        b42_store::settings::enable_file(file.clone());
        let config = Config { file, _turn: turn };
        config.write(text);
        config
    }

    fn write(&self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
    }
}

async fn seeded() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 30, 'percent discount line', 'planned' from repos",
    )
    .await
    .unwrap();
    db
}

/// Start of today or of this month in the host's zone, as SQL.
fn start_of(unit: &str) -> String {
    let zone = b42_store::heartbeat::local_zone().replace('\'', "");
    format!("(date_trunc('{unit}', now() at time zone '{zone}') at time zone '{zone}')")
}

/// A minute ago, and never before today.
fn today() -> String {
    format!(
        "greatest(now() - interval '1 minute', {} + interval '1 second')",
        start_of("day")
    )
}

/// A Codex run that started at the SQL time `started`.
async fn codex_run(db: &TestDb, status: &str, cost: f64, started: &str) {
    static HASH: AtomicU32 = AtomicU32::new(0);
    let hash = HASH.fetch_add(1, Ordering::Relaxed);
    db.exec(&format!(
        "insert into step_runs (feature_id, step, input_hash, status, agent, model, cost_usd, \
                cost_estimated, started_at) \
         select id, 'shape', 'codex-{hash}', '{status}', 'codex', 'gpt-test.1', {cost}, \
                false, {started} \
         from features"
    ))
    .await
    .unwrap();
}

/// The board as loaded now, drawn `width` columns wide, as one line of words.
async fn board(db: &TestDb, width: u16) -> String {
    let app = App::new(load_board(&db.pool).await.unwrap());
    let frame = frame_text(&app, width, 30);
    let words: Vec<&str> = frame.split_whitespace().collect();
    words.join(" ").replace(" %", "%")
}

/// The limits that `board` marks as making work wait. `figures` are `(limit, figure)`; every
/// limit must be drawn with at least one of its figures.
fn marked<'a>(board: &str, figures: &[(&'a str, &str)]) -> BTreeSet<&'a str> {
    for (limit, _) in figures {
        assert!(
            figures.iter().any(|(l, f)| l == limit && board.contains(f)),
            "no figure of {limit}: {board}"
        );
    }
    board
        .match_indices(MARK)
        .map(|(at, _)| {
            figures
                .iter()
                .filter_map(|(limit, f)| board[..at].rfind(f).map(|p| (p, *limit)))
                .max()
                .unwrap_or_else(|| panic!("a mark before every limit: {board}"))
                .1
        })
        .collect()
}

/// `month` and `today` name their figures: the word stands before the figure, after any other.
fn assert_named(board: &str, word: &str, figure: &str, others: &[&str]) {
    let at = board
        .find(figure)
        .unwrap_or_else(|| panic!("no {figure}: {board}"));
    let from = others
        .iter()
        .filter_map(|o| board[..at].rfind(o).map(|p| p + o.len()))
        .max()
        .unwrap_or(0);
    assert!(
        board[from..at].to_lowercase().contains(word),
        "{figure} is not named {word}: {board}"
    );
}

fn assert_names_both_clis(board: &str) {
    let low = board.to_lowercase();
    assert!(low.contains("claude"), "{board}");
    assert!(low.contains("codex"), "{board}");
}

#[tokio::test]
async fn both_limits_on_screen_the_board_shows_claudes_window_and_codex_spend_against_budgets() {
    let _config = Config::with("codex_daily_budget_usd = 5\n");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;
    // Earlier in this month: two days ago, or today in the first days of a month.
    let earlier = format!(
        "greatest({} - interval '2 days', {} + interval '1 second')",
        start_of("day"),
        start_of("month")
    );
    codex_run(&db, "succeeded", 2.0, &earlier).await;
    // Last month is no spend, and a run in flight is not spend yet.
    let last_month = format!("{} - interval '1 day'", start_of("month"));
    codex_run(&db, "succeeded", 7.0, &last_month).await;
    codex_run(&db, "running", 4.0, &today()).await;
    let first_of_month: bool = sqlx::query_scalar(&format!(
        "select {} = {}",
        start_of("day"),
        start_of("month")
    ))
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let day = if first_of_month { "3.25" } else { "1.25" };
    let month = "$3.25 of $10.00";
    let day = format!("${day} of $5.00");

    let b = board(&db, WIDE).await;
    assert_names_both_clis(&b);
    assert_named(&b, "month", month, &["23%", &day]);
    assert_named(&b, "today", &day, &["23%", month]);
    let marks = marked(&b, &[("claude", "23%"), ("month", month), ("day", &day)]);
    assert!(marks.is_empty(), "{marks:?}: {b}");
    db.drop().await;
}

#[tokio::test]
async fn a_narrow_pane_shows_all_limits_uncut() {
    let _config = Config::with("codex_daily_budget_usd = 5\n");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;

    let b = board(&db, NARROW).await;
    assert_names_both_clis(&b);
    let (month, day) = ("$1.25 of $10.00", "$1.25 of $5.00");
    assert_named(&b, "month", month, &["23%", day]);
    assert_named(&b, "today", day, &["23%", month]);
    let marks = marked(&b, &[("claude", "23%"), ("month", month), ("day", day)]);
    assert!(marks.is_empty(), "{marks:?}: {b}");
    db.drop().await;
}

#[tokio::test]
async fn without_a_daily_budget_the_day_shows_its_spend_alone() {
    let _config = Config::with("codex_monthly_budget_usd = 20.5\n");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;

    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        assert!(b.contains("$1.25 of $20.50"), "{b}");
        assert!(b.contains("today $1.25"), "{b}");
        assert!(!b.contains("today $1.25 of"), "{b}");
        assert!(!b.contains(MARK), "{b}");
    }
    db.drop().await;
}

#[tokio::test]
async fn a_used_up_daily_budget_is_marked() {
    let config = Config::with("codex_daily_budget_usd = 1\n");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;

    let figures = [
        ("claude", "23%"),
        ("month", "$1.25 of $10.00"),
        ("day", "$1.25 of $1.00"),
    ];
    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        assert_eq!(marked(&b, &figures), BTreeSet::from(["day"]), "{b}");
    }

    // A budget of 0 is used up before anything was spent.
    config.write("codex_daily_budget_usd = 0\n");
    db.exec("delete from step_runs").await.unwrap();
    let figures = [
        ("claude", "23%"),
        ("month", "$0.00 of $10.00"),
        ("day", "$0.00 of $0.00"),
    ];
    let b = board(&db, NARROW).await;
    assert_eq!(marked(&b, &figures), BTreeSet::from(["day"]), "{b}");
    db.drop().await;
}

#[tokio::test]
async fn a_used_up_monthly_budget_is_marked() {
    // Spend that reaches the budget uses it up.
    let _config = Config::with("codex_monthly_budget_usd = 1.25\ncodex_daily_budget_usd = 5\n");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;

    let figures = [
        ("claude", "23%"),
        ("month", "$1.25 of $1.25"),
        ("day", "$1.25 of $5.00"),
    ];
    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        assert_eq!(marked(&b, &figures), BTreeSet::from(["month"]), "{b}");
    }
    db.drop().await;
}

#[tokio::test]
async fn a_full_claude_window_is_marked() {
    let config = Config::with("");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 92.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;

    let month = "$1.25 of $10.00";
    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        let marks = marked(&b, &[("claude", "92%"), ("month", month)]);
        assert_eq!(marks, BTreeSet::from(["claude"]), "{b}");
    }

    // The settings file says at which share the window is full, as for the cost pane.
    config.write("usage_limit_percent = 95\n");
    let b = board(&db, WIDE).await;
    assert!(b.contains("92%") && !b.contains(MARK), "{b}");
    config.write("usage_limit_percent = 50\n");
    db.exec("update plan_usage_readings set five_hour_pct = 60")
        .await
        .unwrap();
    let b = board(&db, WIDE).await;
    let marks = marked(&b, &[("claude", "60%"), ("month", month)]);
    assert_eq!(marks, BTreeSet::from(["claude"]), "{b}");
    db.drop().await;
}

#[tokio::test]
async fn a_full_seven_day_window_is_marked_as_claudes_limit() {
    let _config = Config::with("");
    let db = seeded().await;
    db.exec(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at, \
             seven_day_pct, seven_day_resets_at) \
         values (now(), 23, now() + interval '2 hours', 92, now() + interval '3 days')",
    )
    .await
    .unwrap();
    codex_run(&db, "succeeded", 1.25, &today()).await;

    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        // Either share of Claude's window may stand before the mark.
        let marks = marked(
            &b,
            &[
                ("claude", "23%"),
                ("claude", "92%"),
                ("month", "$1.25 of $10.00"),
            ],
        );
        assert_eq!(marks, BTreeSet::from(["claude"]), "{b}");
    }
    db.drop().await;
}

#[tokio::test]
async fn a_hit_claude_usage_limit_is_marked_as_claudes_limit() {
    let _config = Config::with("");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;
    db.exec(
        "insert into step_runs (feature_id, step, input_hash, status, exit_reason, ended_at, \
                limit_reset_at) \
         select id, 'design', 'hit', 'failed', 'usage-limit', now(), now() + interval '1 hour' \
         from features",
    )
    .await
    .unwrap();

    for width in [WIDE, NARROW] {
        let b = board(&db, width).await;
        let marks = marked(&b, &[("claude", "23%"), ("month", "$1.25 of $10.00")]);
        assert_eq!(marks, BTreeSet::from(["claude"]), "{b}");
    }
    db.drop().await;
}

#[tokio::test]
async fn three_agent_limits_on_the_board_and_cost_line() {
    let _config =
        Config::with("kimi_daily_budget_usd=1\n[agent.login.codex]\nauth='plan'\nruns=3\nhours=5");
    let db = seeded().await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, "succeeded", 1.25, &today()).await;
    db.exec("update step_runs set agent='kimi' where agent='codex'")
        .await
        .unwrap();
    for screen in [
        board(&db, WIDE).await,
        board(&db, NARROW).await,
        b42_board::db::load_cost_line(&db.pool).await.unwrap(),
    ] {
        assert!(
            screen.contains("codex plan") && screen.contains("0 of 3 runs"),
            "{screen}"
        );
        assert!(
            screen.contains("kimi month $1.25")
                && screen.contains("today $1.25 of $1.00 (runs wait)"),
            "{screen}"
        );
    }
    db.drop().await;
}
