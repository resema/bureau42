//! #386: a step routed to Codex with no model has no price. The daemon says so at once: it
//! refuses to start, or raises one Inbox item, naming the step and the missing key.

use b42_testdb::TestSchema;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Whether `text` names the step and the missing key.
fn names_it(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("test") && (text.contains("model") || text.contains("codex_price"))
}

#[tokio::test]
async fn issue386_an_unpriced_codex_step_shows_at_the_start() {
    let db = TestSchema::create("b42d386").await;
    let pool = b42_store::connect(&db.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config.toml");
    std::fs::write(&config, "[agent.steps.test]\nagent = \"codex\"\n").unwrap();
    let log = home.path().join("b42d.log");
    let mut child = Command::new(env!("CARGO_BIN_EXE_b42d"))
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("B42_HOME", home.path())
        .env("B42_CONFIG", &config)
        .env("B42_DATABASE_URL", &db.url)
        .env_remove("B42_SELF_REPO")
        .env_remove("B42_SUPERVISED")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let (status, items) = loop {
        let status = child.try_wait().unwrap();
        let items: Vec<String> = sqlx::query_scalar(
            "select concat_ws(' ', subject, title, body) from inbox_items where answer is null",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        if status.is_some() || !items.is_empty() || start.elapsed() > Duration::from_secs(20) {
            break (status, items);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    if status.is_none() {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    let said = std::fs::read_to_string(&log).unwrap();
    let refused = status.is_some_and(|s| !s.success()) && names_it(&said);
    let asked = items.len() == 1 && names_it(&items[0]);
    assert!(
        refused || asked,
        "the daemon neither refused to start nor raised one item: status {status:?}, \
         items {items:?}, log: {said}"
    );
    pool.close().await;
}
