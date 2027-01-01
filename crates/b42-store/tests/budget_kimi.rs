//! The Kimi budgets (F367): the generalization of #190's Codex budgets to per-agent keys
//! (`kimi_monthly_budget_usd` and so on). Mirrors `tests/budget.rs`, which stays Codex-only.
//! The settings file is set once per process, so the tests share one file and take turns.

use b42_store::budget::{self, Judgment, Price};
use b42_store::settings;
use std::path::PathBuf;
use tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncMutexGuard};

mod common;
use common::TestDb;

const MODEL: &str = "kimi-k3";

/// The price of [`MODEL`].
const PRICES: &str = "[kimi_price.\"kimi-k3\"]\ninput = 2.0\ncached_input = 0.5\noutput = 8.0\n";

static TURN: AsyncMutex<()> = AsyncMutex::const_new(());

/// The settings file of this test program, and the turn to write it.
struct Config {
    file: PathBuf,
    _turn: AsyncMutexGuard<'static, ()>,
}

impl Config {
    /// Wait for the turn; no file yet. The host's time zone is set to one where it is about
    /// noon, so that a run started a few hours ago started today and in this month.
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
        unsafe { std::env::set_var("TZ", format!("Etc/GMT{sign}{}", offset.abs())) };
        let dir = std::env::temp_dir().join(format!("b42-budget-kimi-{}", std::process::id()));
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

/// A finished run of `agent` that cost `usd`, started `minutes` ago.
async fn spent(db: &TestDb, agent: &str, usd: f64, minutes: i64) {
    sqlx::query(&format!(
        "insert into step_runs \
             (bug_id, step, input_hash, status, agent, cost_usd, cost_estimated, started_at, \
              ended_at) \
         select id, 'fix', '{agent}-{minutes}-{usd}', 'succeeded', '{agent}', {usd}, false, \
                now() - make_interval(mins => {minutes}), now() \
         from bugs"
    ))
    .execute(&db.pool)
    .await
    .unwrap();
}

async fn judge(db: &TestDb, model: Option<&str>) -> anyhow::Result<Judgment> {
    let mut tx = db.pool.begin().await.unwrap();
    let judgment = budget::judge_billed(&mut tx, "kimi", "fix", model).await;
    tx.rollback().await.unwrap();
    judgment
}

#[tokio::test]
async fn kimi_budget_a_run_gets_the_price_of_its_model_from_the_kimi_keys() {
    let config = Config::take().await;
    let db = db().await;
    // Codex keys alone do not fund a Kimi run.
    config.write("[codex_price.\"kimi-k3\"]\ninput = 1\ncached_input = 1\noutput = 1\n");
    let why = match judge(&db, Some(MODEL)).await.unwrap() {
        Judgment::Wait(why) => why,
        start => panic!("the run starts: {start:?}"),
    };
    assert!(why.contains("price") && why.contains(MODEL), "{why}");
    assert!(why.contains("Kimi model"), "{why}");
    // The Kimi keys decide.
    config.priced("");
    assert_eq!(
        judge(&db, Some(MODEL)).await.unwrap(),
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
    // A step without a model has no price, as for Codex.
    let why = match judge(&db, None).await.unwrap() {
        Judgment::Wait(why) => why,
        start => panic!("the run starts: {start:?}"),
    };
    assert!(
        why.contains("no model") && why.contains("Kimi run"),
        "{why}"
    );
    db.drop().await;
}

#[tokio::test]
async fn kimi_budget_spend_is_the_cost_of_kimi_runs_only_and_the_budget_is_named() {
    let config = Config::take().await;
    let db = db().await;
    config.priced("kimi_daily_budget_usd = 5\nkimi_monthly_budget_usd = 100");
    // Codex's spend is none of Kimi's, whatever it cost.
    spent(&db, "codex", 100.0, 1).await;
    spent(&db, "kimi", 4.5, 1).await;
    assert!(matches!(
        judge(&db, Some(MODEL)).await.unwrap(),
        Judgment::Start { .. }
    ));
    spent(&db, "kimi", 0.5, 1).await;
    let why = match judge(&db, Some(MODEL)).await.unwrap() {
        Judgment::Wait(why) => why,
        start => panic!("the run starts: {start:?}"),
    };
    assert!(why.contains("daily Kimi budget"), "{why}");
    assert!(!why.contains("monthly Kimi budget"), "{why}");
    config.priced("kimi_daily_budget_usd = 100\nkimi_monthly_budget_usd = 5");
    let why = match judge(&db, Some(MODEL)).await.unwrap() {
        Judgment::Wait(why) => why,
        start => panic!("the run starts: {start:?}"),
    };
    assert!(why.contains("monthly Kimi budget"), "{why}");
    assert!(!why.contains("daily Kimi budget"), "{why}");
    db.drop().await;
}

#[tokio::test]
async fn kimi_budget_an_invalid_kimi_figure_is_an_error_and_no_run_starts() {
    let config = Config::take().await;
    let db = db().await;
    let bad = [
        "kimi_monthly_budget_usd = -1".to_owned(),
        "kimi_daily_budget_usd = nan".to_owned(),
        "kimi_weekly_budget_usd = 1".to_owned(),
        "[kimi_price.\"kimi-k3\"]\ninput = 1\noutput = 1".to_owned(),
        "[kimi_price.\"kimi-k3\"]\ninput = -1\ncached_input = 1\noutput = 1".to_owned(),
    ];
    for text in bad {
        config.write(&text);
        let e = match judge(&db, Some(MODEL)).await {
            Err(e) => format!("{e:#}"),
            Ok(judgment) => panic!("{text:?} is taken: {judgment:?}"),
        };
        assert!(e.contains("config.toml"), "{text:?}: {e}");
    }
    // Codex's judge reads the same file under its own keys: an invalid Kimi figure
    // does not stop it (each agent's settings are its own, F367).
    let mut tx = db.pool.begin().await.unwrap();
    assert!(
        budget::judge(&mut tx, "fix", Some("gpt-test.1"))
            .await
            .is_ok()
    );
    tx.rollback().await.unwrap();
    // 0 is valid for every figure, and an unknown agent is an error of its own.
    config.write("kimi_monthly_budget_usd = 0\nkimi_daily_budget_usd = 0\n[kimi_price.\"kimi-k3\"]\ninput = 0\ncached_input = 0\noutput = 0\n");
    assert!(matches!(
        judge(&db, Some(MODEL)).await.unwrap(),
        Judgment::Wait(_)
    ));
    db.drop().await;
}

#[tokio::test]
async fn kimi_budget_an_agent_without_keys_is_judged_under_them() {
    // Every billed agent judges under its own keys of the file (F230: no store
    // special-casing): one with none set has no price for its model, so the run waits.
    let _config = Config::take().await;
    let db = db().await;
    let mut tx = db.pool.begin().await.unwrap();
    let j = budget::judge_billed(&mut tx, "gemini", "fix", Some(MODEL))
        .await
        .expect("gemini is judged under its own keys");
    tx.rollback().await.unwrap();
    assert!(matches!(j, Judgment::Wait(_)), "{j:?}");
    db.drop().await;
}
