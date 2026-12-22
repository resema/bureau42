//! `add` raises exactly one toast per item (SYS-11).

use b42_inbox::{Notifier, cli};
use sqlx::{Executor, postgres::PgPoolOptions};
use std::sync::Mutex;

#[derive(Default)]
struct Recorder(Mutex<Vec<(String, String)>>);

impl Notifier for Recorder {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

fn add(kind: &str, options: &[&str]) -> cli::InboxCommand {
    cli::InboxCommand::Add {
        kind: kind.into(),
        subject: "F-7".into(),
        title: "Is this the bug?".into(),
        body: String::new(),
        options: options.iter().map(|s| s.to_string()).collect(),
    }
}

#[tokio::test]
async fn sys11_add_calls_the_notifier_once_with_the_title() {
    let base = std::env::var("B42_TEST_DATABASE_URL").unwrap();
    let schema = format!("t_notify_{}", std::process::id());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&base)
        .await
        .unwrap();
    admin
        .execute(format!("create schema {schema}").as_str())
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&format!("{base}?options=-csearch_path%3D{schema}"))
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();

    let rec = Recorder::default();
    let mut out = Vec::new();
    let code = cli::execute(add("question", &["yes", "no"]), &pool, &rec, &mut out)
        .await
        .unwrap();
    assert_eq!(code, 0);
    // an invalid add raises no toast
    let code = cli::execute(add("question", &["yes"]), &pool, &rec, &mut out)
        .await
        .unwrap();
    assert_eq!(code, 2);

    {
        let calls = rec.0.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].0.contains("F-7"));
        assert_eq!(calls[0].1, "Is this the bug?");
    }

    pool.close().await;
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();
}

#[test]
fn sys11_herdr_notifier_is_silent_outside_herdr() {
    // SAFETY: only this test touches the variable, and it runs no threads.
    unsafe { std::env::remove_var("HERDR_SOCKET_PATH") };
    assert!(b42_inbox::HerdrNotifier::command("t", "b").is_none());
}
