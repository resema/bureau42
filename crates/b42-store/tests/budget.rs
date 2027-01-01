//! The Codex budgets (#190, SYS-124 to SYS-126). The settings file is set once per process, so
//! the tests share one file and take turns.

use b42_store::budget::{self, Judgment, Price};
use b42_store::{settings, usage};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::{Mutex, MutexGuard};

mod common;
use common::TestDb;

const MODEL: &str = "gpt-test.1";

/// The price of [`MODEL`].
const PRICES: &str = "[codex_price.\"gpt-test.1\"]\n\
                      input = 2.0\ncached_input = 0.5\noutput = 8.0\n";

/// Far enough back to be no spend of this day or month.
const LONG_AGO: i32 = 400 * 24 * 60;

static TURN: Mutex<()> = Mutex::const_new(());
static HASH: AtomicU32 = AtomicU32::new(0);

/// The settings file of this test program, and the turn to write it.
struct Config {
    file: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Config {
    /// Wait for the turn; no file yet. The host's time zone is set to one where it is about noon,
    /// so that a run started a few hours ago started today and in this month.
    async fn take() -> Config {
        let turn = TURN.lock().await;
        let hour = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 3600
            % 24;
        // The sign of an `Etc/GMT` zone is the reverse of its offset.
        let offset = 12 - hour as i64;
        let sign = if offset >= 0 { '-' } else { '+' };
        set_zone(&format!("Etc/GMT{sign}{}", offset.abs()));
        let dir = std::env::temp_dir().join(format!("b42-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let _ = std::fs::remove_file(&file);
        settings::enable_file(file.clone());
        Config { file, _turn: turn }
    }

    fn write(&self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
    }

    /// [`PRICES`] after the top level `keys`.
    fn priced(&self, keys: &str) {
        self.write(&format!("{keys}\n{PRICES}"));
    }
}

fn set_zone(zone: &str) {
    // Only the test that has the turn reads or writes it.
    unsafe { std::env::set_var("TZ", zone) };
}

async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('r', 'o/r')")
        .await
        .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 1, 't', 'recorded' from repos",
    )
    .await
    .unwrap();
    db
}

/// A step run that started at the SQL time `started`.
#[allow(clippy::too_many_arguments)]
async fn row_at(
    db: &TestDb,
    agent: &str,
    step: &str,
    status: &str,
    cost: Option<f64>,
    estimated: bool,
    started: &str,
) {
    let hash = HASH.fetch_add(1, Ordering::Relaxed).to_string();
    sqlx::query(&format!(
        "insert into step_runs \
             (bug_id, step, input_hash, status, agent, cost_usd, cost_estimated, started_at, \
              ended_at) \
         select id, $1, $2, $3, $4, $5, $6, {started}, \
                case when $3 = 'running' then null else now() end \
         from bugs"
    ))
    .bind(step)
    .bind(hash)
    .bind(status)
    .bind(agent)
    .bind(cost)
    .bind(estimated)
    .execute(&db.pool)
    .await
    .unwrap();
}

fn ago(minutes: i32) -> String {
    format!("now() - make_interval(mins => {minutes})")
}

/// A finished Codex run of `fix` that cost `usd`, started a minute ago.
async fn spent(db: &TestDb, usd: f64) {
    row_at(db, "codex", "fix", "succeeded", Some(usd), false, &ago(1)).await;
}

/// A Codex run going on, with its expected spend, started `minutes` ago.
async fn running(db: &TestDb, step: &str, usd: f64, minutes: i32) {
    row_at(db, "codex", step, "running", Some(usd), true, &ago(minutes)).await;
}

/// A Codex run of `step` from long ago: history, and no spend of this month.
async fn history(db: &TestDb, step: &str, usd: f64) {
    row_at(
        db,
        "codex",
        step,
        "succeeded",
        Some(usd),
        false,
        &ago(LONG_AGO),
    )
    .await;
}

async fn judge_step(db: &TestDb, step: &str, model: Option<&str>) -> anyhow::Result<Judgment> {
    let mut tx = db.pool.begin().await.unwrap();
    let judgment = budget::judge(&mut tx, step, model).await;
    tx.rollback().await.unwrap();
    judgment
}

/// The expected spend of a run of `step` that may start.
async fn starts(db: &TestDb, step: &str) -> f64 {
    match judge_step(db, step, Some(MODEL)).await.unwrap() {
        Judgment::Start { expected_usd, .. } => expected_usd,
        Judgment::Wait(why) => panic!("the run waits: {why}"),
    }
}

/// Why a run of `fix` with `model` waits.
async fn waits_with(db: &TestDb, model: Option<&str>) -> String {
    match judge_step(db, "fix", model).await.unwrap() {
        Judgment::Wait(why) => why,
        start => panic!("the run starts: {start:?}"),
    }
}

async fn waits(db: &TestDb) -> String {
    waits_with(db, Some(MODEL)).await
}

fn assert_monthly(why: &str) {
    assert!(why.contains("monthly Codex budget"), "{why}");
    assert!(!why.contains("daily Codex budget"), "{why}");
}

fn assert_daily(why: &str) {
    assert!(why.contains("daily Codex budget"), "{why}");
    assert!(!why.contains("monthly Codex budget"), "{why}");
}

#[tokio::test]
async fn codex_budget_tokens_are_priced_per_million() {
    let price = Price {
        input: 2.0,
        cached_input: 0.5,
        output: 8.0,
    };
    assert_eq!(price.cost(0, 0, 0), 0.0);
    assert!((price.cost(1_000_000, 0, 0) - 2.0).abs() < 1e-9);
    assert!((price.cost(0, 1_000_000, 0) - 0.5).abs() < 1e-9);
    assert!((price.cost(0, 0, 1_000_000) - 8.0).abs() < 1e-9);
    // 0.5 + 1.0 + 0.4 dollars.
    assert!((price.cost(250_000, 2_000_000, 50_000) - 1.9).abs() < 1e-9);
}

#[tokio::test]
async fn codex_budget_a_run_with_room_gets_the_price_of_its_model_read_at_each_use() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("");
    assert_eq!(
        judge_step(&db, "fix", Some(MODEL)).await.unwrap(),
        Judgment::Start {
            price: Price {
                input: 2.0,
                cached_input: 0.5,
                output: 8.0
            },
            // No run of the step yet.
            expected_usd: 1.0,
        }
    );
    // Another model beside it, and changed figures: they count at once.
    config.write(
        "[codex_price.\"gpt-test.1\"]\ninput = 3\ncached_input = 1\noutput = 9\n\
         [codex_price.other]\ninput = 0\ncached_input = 0\noutput = 0\n",
    );
    for (model, price) in [(MODEL, (3.0, 1.0, 9.0)), ("other", (0.0, 0.0, 0.0))] {
        let Judgment::Start { price: got, .. } = judge_step(&db, "fix", Some(model)).await.unwrap()
        else {
            panic!("{model} waits");
        };
        assert_eq!((got.input, got.cached_input, got.output), price);
    }
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_model_without_a_price_or_a_step_without_a_model_waits() {
    let config = Config::take().await;
    let db = db().await;
    // No file at all: no price.
    let why = waits(&db).await;
    assert!(why.contains("price") && why.contains(MODEL), "{why}");
    // A price for another model only.
    config.priced("");
    let why = waits_with(&db, Some("gpt-unpriced")).await;
    assert!(
        why.contains("price") && why.contains("gpt-unpriced"),
        "{why}"
    );
    let why = waits_with(&db, None).await;
    assert!(why.contains("model"), "{why}");
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_expected_spend_is_the_075_quantile_of_the_last_20_runs_of_the_step() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("codex_monthly_budget_usd = 100000");
    // Older than the last 20: they would raise the quantile.
    for _ in 0..5 {
        history(&db, "fix", 100.0).await;
    }
    // The last 20 cost 1 to 20 dollars: the 0.75 quantile is 15.25.
    for usd in 1..=20 {
        history(&db, "fix", f64::from(usd)).await;
    }
    // None of the newer rows is one of them: estimated, without a cost, Claude's, another step's.
    for _ in 0..8 {
        row_at(
            &db,
            "codex",
            "fix",
            "failed",
            Some(500.0),
            true,
            &ago(LONG_AGO),
        )
        .await;
        row_at(&db, "codex", "fix", "failed", None, false, &ago(LONG_AGO)).await;
        row_at(
            &db,
            "claude",
            "fix",
            "succeeded",
            Some(500.0),
            false,
            &ago(LONG_AGO),
        )
        .await;
        history(&db, "shape", 500.0).await;
    }
    let expected = starts(&db, "fix").await;
    assert!((expected - 15.25).abs() < 1e-9, "{expected}");
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_expected_spend_is_1_dollar_without_a_run_that_counts() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("");
    row_at(
        &db,
        "codex",
        "fix",
        "failed",
        Some(7.0),
        true,
        &ago(LONG_AGO),
    )
    .await;
    row_at(
        &db,
        "claude",
        "fix",
        "succeeded",
        None,
        false,
        &ago(LONG_AGO),
    )
    .await;
    history(&db, "shape", 7.0).await;
    assert_eq!(starts(&db, "fix").await, 1.0);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_without_the_keys_the_month_has_10_dollars_and_the_day_no_limit() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("");
    spent(&db, 9.5).await;
    starts(&db, "fix").await;
    spent(&db, 0.5).await;
    assert_monthly(&waits(&db).await);
    // With a larger month, no daily limit holds the $10 of today.
    config.priced("codex_monthly_budget_usd = 1000");
    starts(&db, "fix").await;
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_daily_budget_of_0_holds_and_is_named() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("codex_daily_budget_usd = 0");
    assert_daily(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_monthly_budget_of_0_holds_and_is_named_though_the_day_has_room() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("codex_monthly_budget_usd = 0\ncodex_daily_budget_usd = 5");
    assert_monthly(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_spend_is_the_cost_of_codex_runs_only() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("codex_daily_budget_usd = 5");
    row_at(
        &db,
        "claude",
        "fix",
        "succeeded",
        Some(100.0),
        false,
        &ago(1),
    )
    .await;
    row_at(&db, "claude", "fix", "running", Some(100.0), true, &ago(1)).await;
    // Claude's run in flight is none of Codex's: the spend alone decides.
    spent(&db, 4.5).await;
    starts(&db, "fix").await;
    // Failed and estimated runs are spend, whatever their step.
    row_at(&db, "codex", "shape", "failed", Some(0.5), true, &ago(1)).await;
    assert_daily(&waits(&db).await);
    db.drop().await;
}

/// The start of the current `unit` (`day`, `month`) in the zone `zone`, as SQL.
fn start_of(unit: &str, zone: &str) -> String {
    format!("date_trunc('{unit}', now() at time zone '{zone}') at time zone '{zone}'")
}

#[tokio::test]
async fn codex_budget_the_day_is_the_calendar_day_of_the_host() {
    let config = Config::take().await;
    let db = db().await;
    let zone = "Asia/Tokyo";
    set_zone(zone);
    let today = start_of("day", zone);
    let yesterday = format!("{today} - interval '1 second'");
    row_at(
        &db,
        "codex",
        "fix",
        "succeeded",
        Some(100.0),
        false,
        &yesterday,
    )
    .await;
    row_at(&db, "codex", "fix", "succeeded", Some(5.0), false, &today).await;
    config.priced("codex_monthly_budget_usd = 1000\ncodex_daily_budget_usd = 5.5");
    starts(&db, "fix").await;
    config.priced("codex_monthly_budget_usd = 1000\ncodex_daily_budget_usd = 5");
    assert_daily(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_the_month_is_the_calendar_month_of_the_host() {
    let config = Config::take().await;
    let db = db().await;
    let zone = "Asia/Tokyo";
    set_zone(zone);
    let month = start_of("month", zone);
    let last_month = format!("{month} - interval '1 second'");
    row_at(
        &db,
        "codex",
        "fix",
        "succeeded",
        Some(100.0),
        false,
        &last_month,
    )
    .await;
    row_at(&db, "codex", "fix", "succeeded", Some(5.0), false, &month).await;
    config.priced("codex_monthly_budget_usd = 5.5");
    starts(&db, "fix").await;
    config.priced("codex_monthly_budget_usd = 5");
    assert_monthly(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_with_none_in_flight_the_spend_alone_decides() {
    let config = Config::take().await;
    let db = db().await;
    spent(&db, 4.5).await;
    // The new run is expected at $1 and would pass the budget: it starts all the same.
    config.priced("codex_daily_budget_usd = 5");
    assert_eq!(starts(&db, "fix").await, 1.0);
    config.priced("codex_daily_budget_usd = 4.5");
    assert_daily(&waits(&db).await);
    config.priced("codex_monthly_budget_usd = 4.5");
    assert_monthly(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_with_runs_in_flight_spend_and_expected_spend_must_stay_under() {
    let config = Config::take().await;
    let db = db().await;
    // The 0.75 quantile of `fix` is 1.0.
    for usd in [0.5, 0.5, 0.5, 2.5] {
        history(&db, "fix", usd).await;
    }
    spent(&db, 2.0).await;
    running(&db, "shape", 1.5, 1).await;
    running(&db, "test", 0.5, 1).await;
    // 2 spent, 2 in flight and 1 for the new run: 5.
    config.priced("codex_daily_budget_usd = 5");
    assert_daily(&waits(&db).await);
    config.priced("codex_daily_budget_usd = 5.25");
    assert_eq!(starts(&db, "fix").await, 1.0);
    config.priced("codex_monthly_budget_usd = 5");
    assert_monthly(&waits(&db).await);
    config.priced("codex_monthly_budget_usd = 5.25");
    starts(&db, "fix").await;
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_run_running_under_120_minutes_is_in_flight_and_not_spend() {
    let config = Config::take().await;
    let db = db().await;
    running(&db, "fix", 3.0, usage::IN_FLIGHT_MINUTES - 1).await;
    // 3 in flight and $1 for the new run; counted as spend too it would be 7.
    config.priced("codex_daily_budget_usd = 4.25");
    starts(&db, "fix").await;
    config.priced("codex_daily_budget_usd = 4");
    assert_daily(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_run_running_longer_than_120_minutes_is_spend() {
    let config = Config::take().await;
    let db = db().await;
    running(&db, "fix", 3.0, usage::IN_FLIGHT_MINUTES + 1).await;
    // None in flight: the spend of 3 alone decides.
    config.priced("codex_daily_budget_usd = 3.5");
    starts(&db, "fix").await;
    config.priced("codex_daily_budget_usd = 3");
    assert_daily(&waits(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_a_run_starts_only_while_both_budgets_have_room() {
    let config = Config::take().await;
    let db = db().await;
    spent(&db, 3.0).await;
    config.priced("codex_monthly_budget_usd = 20\ncodex_daily_budget_usd = 3");
    assert_daily(&waits(&db).await);
    config.priced("codex_monthly_budget_usd = 3\ncodex_daily_budget_usd = 20");
    assert_monthly(&waits(&db).await);
    config.priced("codex_monthly_budget_usd = 20\ncodex_daily_budget_usd = 20");
    starts(&db, "fix").await;
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_is_judged_under_the_admission_lock_of_the_plan_window() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("");
    let free = async || -> bool {
        let mut tx = db.pool.begin().await.unwrap();
        let free = sqlx::query_scalar(
            "select pg_try_advisory_xact_lock( \
                 hashtextextended(current_schema() || ':plan-window', 0))",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        tx.rollback().await.unwrap();
        free
    };
    let mut tx = db.pool.begin().await.unwrap();
    let judgment = budget::judge(&mut tx, "fix", Some(MODEL)).await.unwrap();
    assert!(matches!(judgment, Judgment::Start { .. }), "{judgment:?}");
    // Held until the transaction that records the run ends.
    assert!(!free().await);
    tx.commit().await.unwrap();
    assert!(free().await);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_the_settings_file_keeps_the_agent_table_and_the_other_keys_readable() {
    let config = Config::take().await;
    let db = db().await;
    config.write(&format!(
        "usage_limit_percent = 95\nallowed_hosts = [\"example.org\"]\n\
         codex_monthly_budget_usd = 20.5\ncodex_daily_budget_usd = 2\n\
         [agent]\ndefault = \"claude\"\n{PRICES}"
    ));
    starts(&db, "fix").await;
    assert_eq!(settings::usage_limit().unwrap(), Some(0.95));
    assert_eq!(settings::allowed_hosts().unwrap(), ["example.org"]);
    db.drop().await;
}

#[tokio::test]
async fn codex_budget_an_invalid_settings_file_is_an_error_and_no_run_starts() {
    let config = Config::take().await;
    let db = db().await;
    let price = |fields: &str| format!("[codex_price.\"{MODEL}\"]\n{fields}\n");
    let bad = [
        "codex_monthly_budget_usd = -1".to_owned(),
        "codex_monthly_budget_usd = nan".to_owned(),
        "codex_monthly_budget_usd = \"10\"".to_owned(),
        "codex_daily_budget_usd = -0.5".to_owned(),
        "codex_daily_budget_usd = nan".to_owned(),
        "codex_weekly_budget_usd = 1".to_owned(),
        price("cached_input = 1\noutput = 1"),
        price("input = 1\noutput = 1"),
        price("input = 1\ncached_input = 1"),
        price("input = -1\ncached_input = 1\noutput = 1"),
        price("input = 1\ncached_input = 1\noutput = 1\nreasoning = 1"),
    ];
    for text in bad {
        config.write(&text);
        let e = match judge_step(&db, "fix", Some(MODEL)).await {
            Err(e) => format!("{e:#}"),
            Ok(judgment) => panic!("{text:?} is taken: {judgment:?}"),
        };
        assert!(e.contains("config.toml"), "{text:?}: {e}");
        // The same file stops a Claude run.
        let mut tx = db.pool.begin().await.unwrap();
        assert!(usage::guard(&mut tx, 2.5, "fix").await.is_err(), "{text:?}");
    }
    // 0 is valid for every figure.
    config.write(&format!(
        "codex_monthly_budget_usd = 0\ncodex_daily_budget_usd = 0\n{}",
        price("input = 0\ncached_input = 0\noutput = 0")
    ));
    waits(&db).await;
    db.drop().await;
}

#[tokio::test]
async fn plan_starts_and_limit_hits_are_isolated_from_api_and_other_agents() {
    let config = Config::take().await;
    config.priced("codex_monthly_budget_usd = 1.50");
    let db = db().await;
    spent(&db, 1.0).await;
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        usage::judge_runs(&mut tx, "codex", (1, 5)).await.unwrap(),
        None
    );
    sqlx::query(
        "insert into step_runs (bug_id,step,input_hash,status,agent,counted_plan)
        select id,'fix','plan','running','codex',true from bugs",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let mut api = db.pool.begin().await.unwrap();
    assert!(matches!(
        budget::judge(&mut api, "fix", Some(MODEL)).await.unwrap(),
        Judgment::Start { .. }
    ));
    api.rollback().await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    assert!(
        usage::judge_runs(&mut tx, "codex", (1, 5))
            .await
            .unwrap()
            .unwrap()
            .contains("codex plan")
    );
    assert_eq!(
        usage::judge_runs(&mut tx, "other", (1, 5)).await.unwrap(),
        None
    );
    sqlx::query("update step_runs set status='failed',exit_reason='usage-limit',ended_at=now() where counted_plan").execute(&mut *tx).await.unwrap();
    assert!(
        usage::judge_runs(&mut tx, "codex", (5, 5))
            .await
            .unwrap()
            .unwrap()
            .contains("limit hit")
    );
    sqlx::query("update step_runs set started_at=now()-interval '7 hours',ended_at=now()-interval '6 hours' where counted_plan").execute(&mut *tx).await.unwrap();
    assert_eq!(
        usage::judge_runs(&mut tx, "codex", (1, 5)).await.unwrap(),
        None
    );
    tx.rollback().await.unwrap();
    db.drop().await;
}
