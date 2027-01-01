//! SYS-45: the cost and DB panes read Postgres (read only).

mod common;

use b42_board::cost::{CostApp, Outcome};
use b42_board::cost_render::frame_text;
use b42_board::db::{load_cost, load_cost_line, load_db};
use b42_board::dbpane::Level;
use common::TestDb;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

async fn seed(db: &TestDb) {
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    // Two features (one planned, one at shaped) and a bug.
    db.exec(
        "insert into features (repo_id, issue_number, title, state, handoff, handoff_step) \
         select id, 30, 'percent discount line', 'planned', '## State\ncut done\n', 'cut' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 31, 'gift wrapping fee', 'shaped' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 'rounding', 'done' from repos",
    )
    .await
    .unwrap();
}

/// A step run of feature `issue`, started `ago` ago.
#[allow(clippy::too_many_arguments)]
async fn feature_run(
    db: &TestDb,
    issue: i32,
    step: &str,
    hash: &str,
    status: &str,
    reason: Option<&str>,
    usage: Option<f64>,
    ago: &str,
) {
    // A run under a day old that is not running never starts before the start of today in the host's zone (as the
    // board counts it), so "today" fixtures hold at any time of day, also just after midnight.
    let zone = b42_store::heartbeat::local_zone().replace('\'', "");
    let started = if ago.contains("day") || status == "running" {
        format!("now() - interval '{ago}'")
    } else {
        format!(
            "greatest(now() - interval '{ago}', \
             (date_trunc('day', now() at time zone '{zone}') at time zone '{zone}') \
             + interval '1 second')"
        )
    };
    db.exec(&format!(
        "insert into step_runs (feature_id, step, input_hash, status, exit_reason, model, \
                tokens_in, tokens_out, cache_read, cache_write, plan_usage, wall_s, \
                transcript_path, started_at) \
         select id, '{step}', '{hash}', '{status}', {reason}, 'claude-sonnet-5-5', \
                {tokens}, {usage}, '/x/runs/1/transcript.jsonl', {started} \
         from features where issue_number = {issue}",
        reason = reason.map_or("null".to_owned(), |r| format!("'{r}'")),
        tokens = if usage.is_some() {
            "11, 1000, 300, 89"
        } else {
            "null, null, null, null"
        },
        usage = usage.map_or("null, null".to_owned(), |u| format!("{u}, 120")),
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn sys45_the_cost_pane_adds_tokens_and_pu_and_keeps_the_handoff_of_the_newest_run() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.1),
        "1 minute",
    )
    .await;
    feature_run(
        &db,
        30,
        "cut",
        "b",
        "succeeded",
        None,
        Some(0.2),
        "30 seconds",
    )
    .await;
    feature_run(
        &db,
        30,
        "shape",
        "c",
        "succeeded",
        None,
        Some(0.3),
        "40 seconds",
    )
    .await;
    feature_run(
        &db,
        31,
        "shape",
        "d",
        "failed",
        Some("agent-error"),
        Some(0.0),
        "20 seconds",
    )
    .await;
    feature_run(
        &db,
        31,
        "design",
        "e",
        "failed",
        Some("lost"),
        None,
        "10 seconds",
    )
    .await;
    feature_run(&db, 31, "check", "f", "running", None, None, "5 seconds").await;
    // An old run counts for the total and the month, not for today.
    feature_run(
        &db,
        30,
        "design",
        "g",
        "succeeded",
        None,
        Some(0.4),
        "3 days",
    )
    .await;

    let v = load_cost(&db.pool).await.unwrap();
    assert_eq!(v.all_runs, 7);
    assert!((v.all_pu - 1.0).abs() < 1e-9, "{}", v.all_pu);
    assert_eq!(v.all_features, 2);
    // Features that reached planned: feature 30, whose runs cost 0.1 + 0.2 + 0.3 + 0.4.
    let (avg, n) = v.per_feature.unwrap();
    assert_eq!(n, 1);
    assert!((avg - 1.0).abs() < 1e-9, "{avg}");

    // Newest first, each with its feature's reference and title.
    let ids: Vec<(&str, &str)> = v
        .runs
        .iter()
        .map(|r| (r.step.as_str(), r.task.as_str()))
        .collect();
    assert_eq!(ids[0], ("check", "demo F31 gift wrapping fee"));
    assert_eq!(ids[1], ("design", "demo F31 gift wrapping fee"));
    assert_eq!(v.runs[0].outcome, Outcome::Running);
    assert_eq!(v.runs[1].outcome, Outcome::Lost);
    assert_eq!(v.runs[2].outcome, Outcome::Failed("agent-error".into()));
    // Tokens are the four counters added.
    let cut_new = v
        .runs
        .iter()
        .find(|r| r.step == "cut" && r.pu == Some(0.2))
        .unwrap();
    assert_eq!(cut_new.tokens, Some(11 + 1000 + 300 + 89));
    assert_eq!(cut_new.wall_s, Some(120.0));
    assert!(cut_new.has_transcript);
    // Only the newest cut run carries the feature's cut handoff.
    assert_eq!(cut_new.handoff, "## State\ncut done\n");
    let cut_old = v
        .runs
        .iter()
        .find(|r| r.step == "cut" && r.pu == Some(0.1))
        .unwrap();
    assert_eq!(cut_old.handoff, "");
    let shape = v
        .runs
        .iter()
        .find(|r| r.step == "shape" && r.pu == Some(0.3))
        .unwrap();
    assert_eq!(
        shape.handoff, "",
        "the handoff is the cut step's, not shape's"
    );

    // Today by kind: the 3-day-old run is not in it.
    let kind = |k: &str| v.kinds.iter().find(|r| r.kind == k).unwrap();
    assert_eq!(kind("cut").count, 2);
    assert!((kind("cut").pu - 0.3).abs() < 1e-9);
    assert_eq!(kind("design").count, 1);
    assert_eq!(kind("shape").count, 2);
    assert_eq!(kind("cut").tokens, 2 * 1400);
    assert_eq!(kind("rebase").count, 0, "a kind without runs has a row");
    assert!((v.today_pu - 0.6).abs() < 1e-9, "{}", v.today_pu);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_cost_pane_of_an_empty_database_is_empty_not_an_error() {
    let db = TestDb::migrated().await;
    let v = load_cost(&db.pool).await.unwrap();
    assert!(v.runs.is_empty() && v.per_feature.is_none());
    assert_eq!((v.all_runs, v.today_pu), (0, 0.0));
    assert_eq!(v.window.used_pu, 0.0);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_cost_line_has_today_the_window_and_the_runs_in_flight() {
    // No settings file: the month's budget is $10 and the day has none.
    let _config = Config::take();
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    feature_run(
        &db,
        30,
        "shape",
        "b",
        "running",
        None,
        Some(0.07),
        "5 seconds",
    )
    .await;
    // $2.28 at $4 per pu. Without a reading the window has no share, whatever the runs used.
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.starts_with("cost  today 0.57 pu · $2.28   plan window not read   running now"),
        "{line}"
    );
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.starts_with("cost  today 0.57 pu · $2.28   plan window 23 % (claude) · frees "),
        "{line}"
    );
    assert!(line.contains(" · runs wait at 85 %   "), "{line}");
    assert!(
        line.ends_with(
            "running now 0.07 pu   codex month $0.00 of $10.00 · today $0.00   4 data ›"
        ),
        "{line}"
    );
    db.drop().await;
}

#[tokio::test]
async fn sys45_a_feature_that_waits_on_an_open_inbox_item_is_not_stuck() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec("update features set state = 'shaped', updated_at = now() - interval '2 hours' where issue_number = 30")
        .await
        .unwrap();
    db.exec(
        "insert into inbox_items (kind, subject, title, options) \
         values ('intent', 'demo F30', 't', array['approve'])",
    )
    .await
    .unwrap();
    db.exec(
        "update features set inbox_item_id = (select max(id) from inbox_items) \
         where issue_number = 30",
    )
    .await
    .unwrap();
    let v = load_db(&db.pool).await.unwrap();
    let stuck = |v: &b42_board::dbpane::DbView| {
        v.watch
            .iter()
            .find(|w| w.label.starts_with("features"))
            .unwrap()
            .count
    };
    assert_eq!(stuck(&v), 0, "it waits for the owner");
    // Once the owner answered, the feature that did not move is stuck again.
    db.exec("update inbox_items set answer = 'approve', answered_at = now()")
        .await
        .unwrap();
    assert_eq!(stuck(&load_db(&db.pool).await.unwrap()), 1);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_db_pane_reports_migration_size_tables_and_what_to_watch() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    b42_store::heartbeat::beat(&db.pool).await.unwrap();
    // A feature that did not move for two hours, one that did.
    db.exec("update features set state = 'shaped', updated_at = now() - interval '2 hours' where issue_number = 30")
        .await
        .unwrap();
    db.exec("update features set updated_at = now() where issue_number = 31")
        .await
        .unwrap();
    // A run running for two hours (a cut, so both shape runs below still fall today), an inbox item open for two days, a failed queue entry today.
    feature_run(&db, 31, "cut", "a", "running", None, None, "2 hours").await;
    for hash in ["b", "c"] {
        feature_run(
            &db,
            31,
            "shape",
            hash,
            "succeeded",
            None,
            Some(0.1),
            "1 minute",
        )
        .await;
    }
    db.exec(
        "insert into inbox_items (kind, subject, title, options, created_at) \
         values ('intent', 'demo F30', 't', array['approve'], now() - interval '2 days')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state, detail) \
         select id, 9, 'b', 'failed', 'conflict with main' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into feature_ids (feature_id, kind, first, count) \
         select id, 'SYS', 1, 4 from features where issue_number = 30",
    )
    .await
    .unwrap();

    let v = load_db(&db.pool).await.unwrap();
    let (version, description) = v.migration.clone().unwrap();
    assert!(version >= 20 && !description.is_empty());
    assert!(v.size_bytes > 0);
    assert!(v.heartbeat_fresh());
    let w = |label: &str| v.watch.iter().find(|w| w.label.starts_with(label)).unwrap();
    assert_eq!(
        (w("runs running").count, w("runs running").level),
        (1, Level::Warn)
    );
    assert_eq!((w("features").count, w("features").level), (1, Level::Warn));
    assert!(w("features").holds[0].starts_with("demo F30 · shaped · 2 h"));
    assert_eq!(w("inbox").count, 1);
    assert!(w("inbox").holds[0].starts_with("item 1 · intent · demo F30 · 2 d"));
    assert_eq!(w("queue").count, 1);
    assert_eq!(w("queue").holds, ["PR #9 · conflict with main"]);
    // Two shape runs of feature 31 today: one rerun.
    assert_eq!(w("reruns").count, 1);
    assert_eq!(w("reruns").holds, ["demo F31 · shape ran 2x"]);
    assert_eq!(w("reserved").holds, ["SYS 1"]);

    // Every table of the schema but the migration log, with its row count and detail.
    let names: Vec<&str> = v.tables.iter().map(|t| t.name.as_str()).collect();
    for t in [
        "bugs",
        "daemon_heartbeat",
        "decision_items",
        "feature_checks",
        "feature_ids",
        "features",
        "inbox_items",
        "queue_entries",
        "repos",
        "stories",
        "step_runs",
    ] {
        assert!(names.contains(&t), "{t} in {names:?}");
    }
    assert!(!names.contains(&"_sqlx_migrations"));
    let t = |n: &str| v.tables.iter().find(|t| t.name == n).unwrap();
    assert_eq!(t("features").rows, 2);
    assert_eq!(t("features").detail, "shaped 2");
    assert_eq!(t("step_runs").detail, "succeeded 2 · running 1");
    assert_eq!(t("inbox_items").detail, "open 1 · answered 0");
    assert_eq!(t("repos").detail, "demo");
    assert_eq!(t("queue_entries").detail, "failed 1");
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_db_pane_of_an_empty_database_watches_nothing_and_has_no_heartbeat() {
    let db = TestDb::migrated().await;
    let v = load_db(&db.pool).await.unwrap();
    assert_eq!(v.heartbeat_age, None);
    assert!(v.watch.iter().all(|w| w.level == Level::Ok && w.count == 0));
    assert!(v.tables.iter().all(|t| t.rows == 0));
    db.drop().await;
}

#[tokio::test]
async fn real_usage_the_cost_line_and_pane_use_a_valid_reading_and_show_none_when_it_is_stale() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    db.exec(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at, \
             seven_day_pct, seven_day_resets_at) \
         values (now(), 42, now() + interval '2 hours', 11, now() + interval '3 days')",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window 42 % (claude) · frees "),
        "{line}"
    );
    let v = load_cost(&db.pool).await.unwrap();
    assert_eq!(v.window.claude_pct, Some(42.0));
    assert_eq!(v.window.seven_day.as_ref().map(|s| s.pct), Some(11.0));

    // The window rolled: no share is left, and the runs' 0.5 pu (20 %) does not stand in.
    db.exec(
        "update plan_usage_readings set five_hour_resets_at = now() - interval '1 minute', \
             seven_day_resets_at = now() - interval '1 minute'",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window not read   "), "{line}");
    let w = load_cost(&db.pool).await.unwrap().window;
    assert_eq!((w.claude_pct, w.frees_at, w.seven_day), (None, None, None));

    // A reading that is 31 minutes old is not shown as (claude), even before its window resets.
    db.exec(
        "update plan_usage_readings set at = now() - interval '31 minutes', \
             five_hour_resets_at = now() + interval '2 hours', \
             seven_day_resets_at = now() + interval '3 days'",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window not read   "), "{line}");
    // A read that failed since is shown with its reason.
    let mut conn = db.pool.acquire().await.unwrap();
    b42_store::usage::record_read_failure(&mut conn, "no claude")
        .await
        .unwrap();
    drop(conn);
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window unknown · runs wait, usage cannot be read: no claude   "),
        "{line}"
    );
    db.exec("delete from plan_usage_readings where read_error is not null")
        .await
        .unwrap();
    db.exec("update plan_usage_readings set at = now() - interval '29 minutes'")
        .await
        .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window 42 % (claude)"), "{line}");
    db.drop().await;
}

// #190, story cost-limits: the cost pane and the cost line show both limits.

/// One settings file per test program; the tests that write it take turns.
static SETTINGS_TURN: Mutex<()> = Mutex::new(());

struct Config {
    file: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Config {
    /// Wait for the turn; there is no file yet.
    fn take() -> Config {
        let turn = SETTINGS_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("b42-board-cost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let _ = std::fs::remove_file(&file);
        // Only the test that has the turn writes it; the file is the same every time.
        unsafe { std::env::set_var(b42_store::settings::FILE_ENV, &file) };
        b42_store::settings::enable_file(file.clone());
        Config { file, _turn: turn }
    }

    fn write(&self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
    }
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

/// A Codex run of feature `issue` that started at the SQL time `started`; its run id.
async fn codex_run(
    db: &TestDb,
    issue: i32,
    step: &str,
    status: &str,
    cost: f64,
    estimated: bool,
    started: &str,
) -> i64 {
    static HASH: AtomicU32 = AtomicU32::new(0);
    let hash = HASH.fetch_add(1, Ordering::Relaxed);
    sqlx::query_scalar(&format!(
        "insert into step_runs (feature_id, step, input_hash, status, agent, model, cost_usd, \
                cost_estimated, started_at) \
         select id, '{step}', 'codex-{hash}', '{status}', 'codex', 'gpt-test.1', {cost}, \
                {estimated}, {started} \
         from features where issue_number = {issue} returning id::bigint"
    ))
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// What the cost line says between the runs in flight and `4 data ›`.
fn codex_part(line: &str) -> String {
    let part = line
        .split_once("running now ")
        .and_then(|(_, rest)| rest.split_once(" pu"))
        .and_then(|(_, rest)| rest.strip_suffix("4 data ›"));
    match part {
        Some(part) => part.trim().to_owned(),
        None => panic!("not a cost line: {line}"),
    }
}

async fn pane(db: &TestDb) -> String {
    let app = CostApp::new(load_cost(&db.pool).await.unwrap());
    frame_text(&app, 120, 60)
}

/// The pane shows `want` beside Claude's window: in the part of the plan window.
fn assert_beside_the_window(pane: &str, want: &str) {
    let window = pane
        .split_once("plan window · 5 h")
        .and_then(|(_, rest)| rest.split_once("today by kind"))
        .map(|(window, _)| window)
        .unwrap_or_else(|| panic!("no plan window:\n{pane}"));
    assert!(window.contains(want), "{want}\n{pane}");
}

/// The row of run `id` in the list of containers.
fn run_row(pane: &str, id: i64) -> &str {
    let name = format!("run {id} ");
    pane.lines()
        .find(|l| l.contains(&name))
        .unwrap_or_else(|| panic!("no row of run {id}:\n{pane}"))
}

/// Both the line and the pane show `want` as the Codex part.
async fn assert_both_show(db: &TestDb, want: &str) {
    let line = load_cost_line(&db.pool).await.unwrap();
    assert_eq!(codex_part(&line), want, "{line}");
    assert_beside_the_window(&pane(db).await, want);
}

#[tokio::test]
async fn sys127_both_limits_show_claudes_window_and_the_codex_spend_against_its_budgets() {
    let config = Config::take();
    config.write("codex_daily_budget_usd = 5\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    codex_run(&db, 30, "shape", "succeeded", 1.0, false, &today()).await;
    // A run that reported no tokens is spend at its estimate.
    codex_run(&db, 30, "design", "failed", 0.25, true, &today()).await;
    // Earlier in this month: two days ago, or today in the first days of a month.
    let earlier = format!(
        "greatest({} - interval '2 days', {} + interval '1 second')",
        start_of("day"),
        start_of("month")
    );
    codex_run(&db, 30, "check", "succeeded", 2.0, false, &earlier).await;
    // Last month is no spend, and a run in flight is not spend yet.
    let last_month = format!("{} - interval '1 day'", start_of("month"));
    codex_run(&db, 30, "cut", "succeeded", 7.0, false, &last_month).await;
    codex_run(&db, 31, "shape", "running", 4.0, true, &today()).await;
    let first_of_month: bool = sqlx::query_scalar(&format!(
        "select {} = {}",
        start_of("day"),
        start_of("month")
    ))
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let day = if first_of_month { "3.25" } else { "1.25" };
    let want = format!("codex month $3.25 of $10.00 · today ${day} of $5.00");

    assert_both_show(&db, &want).await;
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window 23 % (claude) · frees "),
        "{line}"
    );
    assert!(line.contains(" · runs wait at 85 %   "), "{line}");
    let pane = pane(&db).await;
    assert_beside_the_window(&pane, "23% used");
    assert!(!pane.contains("(runs wait)"), "{pane}");
    db.drop().await;
}

#[tokio::test]
async fn sys127_without_a_daily_budget_the_day_shows_its_spend_alone() {
    let config = Config::take();
    config.write("codex_monthly_budget_usd = 20.5\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    codex_run(&db, 30, "shape", "succeeded", 1.25, false, &today()).await;

    assert_both_show(&db, "codex month $1.25 of $20.50 · today $1.25").await;
    db.drop().await;
}

#[tokio::test]
async fn sys127_a_used_up_day_is_marked_and_the_month_is_not() {
    let config = Config::take();
    config.write("codex_daily_budget_usd = 1\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    codex_run(&db, 30, "shape", "succeeded", 1.25, false, &today()).await;

    assert_both_show(
        &db,
        "codex month $1.25 of $10.00 · today $1.25 of $1.00 (runs wait)",
    )
    .await;
    // Claude has room: its window is not marked.
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains(" · runs wait at 85 %   "), "{line}");
    assert!(!pane(&db).await.contains("new runs wait"));

    // A budget of 0 is used up before anything was spent.
    config.write("codex_daily_budget_usd = 0\n");
    db.exec("delete from step_runs").await.unwrap();
    assert_both_show(
        &db,
        "codex month $0.00 of $10.00 · today $0.00 of $0.00 (runs wait)",
    )
    .await;
    db.drop().await;
}

#[tokio::test]
async fn sys127_a_used_up_month_is_marked_and_the_day_is_not() {
    let config = Config::take();
    config.write("codex_monthly_budget_usd = 1\ncodex_daily_budget_usd = 5\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    codex_run(&db, 30, "shape", "succeeded", 1.25, false, &today()).await;

    assert_both_show(
        &db,
        "codex month $1.25 of $1.00 (runs wait) · today $1.25 of $5.00",
    )
    .await;

    // Spend that reaches the budget uses it up.
    config.write("codex_monthly_budget_usd = 1.25\ncodex_daily_budget_usd = 5\n");
    assert_both_show(
        &db,
        "codex month $1.25 of $1.25 (runs wait) · today $1.25 of $5.00",
    )
    .await;
    db.drop().await;
}

#[tokio::test]
async fn sys127_a_full_claude_window_is_marked_and_codex_with_room_is_not() {
    let _config = Config::take();
    let db = TestDb::migrated().await;
    seed(&db).await;
    b42_testdb::seed_usage_reading(&db.pool, 92.0).await;
    codex_run(&db, 30, "shape", "succeeded", 1.25, false, &today()).await;

    assert_both_show(&db, "codex month $1.25 of $10.00 · today $1.25").await;
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window 92 % (claude) · runs wait, free "),
        "{line}"
    );
    let pane = pane(&db).await;
    assert_beside_the_window(&pane, "new runs wait (SYS-38)");
    assert!(!pane.contains("(runs wait)"), "{pane}");
    db.drop().await;
}

#[tokio::test]
async fn sys127_the_pane_shows_a_codex_run_and_a_claude_run_going_on_together() {
    let _config = Config::take();
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(&db, 31, "shape", "a", "running", None, None, "5 seconds").await;
    let claude: i64 = sqlx::query_scalar("select id::bigint from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let codex = codex_run(&db, 30, "design", "running", 1.5, true, &today()).await;

    let pane = pane(&db).await;
    let row = run_row(&pane, codex);
    assert!(row.contains("codex") && !row.contains("claude"), "{pane}");
    assert!(row.contains("running") && row.contains("~$1.50"), "{pane}");
    let row = run_row(&pane, claude);
    assert!(row.contains("claude") && !row.contains("codex"), "{pane}");
    assert!(row.contains("running") && !row.contains('$'), "{pane}");
    db.drop().await;
}

#[tokio::test]
async fn sys127_the_pane_names_each_runs_cli_and_marks_estimated_codex_dollars() {
    let _config = Config::take();
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    let claude: i64 = sqlx::query_scalar("select id::bigint from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let priced = codex_run(&db, 30, "shape", "succeeded", 0.42, false, &today()).await;
    let killed = codex_run(&db, 31, "design", "failed", 0.25, true, &today()).await;

    let pane = pane(&db).await;
    let row = run_row(&pane, priced);
    assert!(row.contains("codex") && row.contains("$0.42"), "{pane}");
    assert!(!row.contains('~'), "{pane}");
    let row = run_row(&pane, killed);
    assert!(row.contains("codex") && row.contains("~$0.25"), "{pane}");
    let row = run_row(&pane, claude);
    assert!(row.contains("claude") && row.contains("$2.00"), "{pane}");
    assert!(!row.contains("codex") && !row.contains('~'), "{pane}");
    db.drop().await;
}

#[tokio::test]
async fn sys127_codex_dollars_are_not_added_to_pu_or_the_200_dollar_budget() {
    let config = Config::take();
    config.write("codex_monthly_budget_usd = 100\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    feature_run(
        &db,
        30,
        "shape",
        "b",
        "running",
        None,
        Some(0.07),
        "5 seconds",
    )
    .await;
    codex_run(&db, 30, "design", "succeeded", 30.0, false, &today()).await;
    codex_run(&db, 31, "shape", "running", 9.0, true, &today()).await;

    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.starts_with("cost  today 0.57 pu · $2.28   "), "{line}");
    assert!(line.contains("running now 0.07 pu   "), "{line}");
    assert_eq!(
        codex_part(&line),
        "codex month $30.00 of $100.00 · today $30.00"
    );

    let v = load_cost(&db.pool).await.unwrap();
    for pu in [v.today_pu, v.month_pu, v.all_pu] {
        assert!((pu - 0.57).abs() < 1e-9, "{pu}");
    }
    assert!((v.running_pu - 0.07).abs() < 1e-9, "{}", v.running_pu);
    let pane = frame_text(&CostApp::new(v), 120, 60);
    assert!(pane.contains("$2.28"), "{pane}");
    assert!(pane.contains("of $200 · 1.1 %"), "{pane}");
    assert_beside_the_window(&pane, "codex month $30.00 of $100.00 · today $30.00");
    db.drop().await;
}

#[tokio::test]
async fn codex_plan_shows_count_and_wait_without_a_dollar_estimate() {
    let config = Config::take();
    config.write("[agent.login.codex]\nauth='plan'\nruns=1\nhours=5\n");
    let db = TestDb::migrated().await;
    seed(&db).await;
    let id = codex_run(&db, 30, "shape", "running", 0.0, false, "now()").await;
    db.exec("update step_runs set counted_plan=true,cost_usd=null where agent='codex'")
        .await
        .unwrap();
    let want = "codex plan · 1 of 1 runs in 5 h (runs wait)";
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains(want), "{line}");
    let frame = pane(&db).await;
    assert_beside_the_window(&frame, want);
    let row = run_row(&frame, id);
    assert!(row.contains("[plan]") && !row.contains('$'), "{row}");
    db.drop().await;
}
