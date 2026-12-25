//! `add` raises exactly one toast per item (SYS-11).

use b42_inbox::{Notifier, cli};
use b42_testdb::TestSchema;
use sqlx::postgres::PgPoolOptions;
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
    let schema = TestSchema::create("notify").await;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&schema.url)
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
}

#[test]
fn sys11_herdr_notifier_is_silent_when_the_instance_is_not_running() {
    let home = std::env::temp_dir().join(format!("b42-notify-{}", std::process::id()));
    let n = b42_inbox::HerdrNotifier::new(b42_herdr::Herdr::at(&home).unwrap());
    assert!(n.command("t", "b").is_none());
}

#[test]
fn sys11_herdr_notifier_toasts_in_the_instance_only() {
    let home = std::env::temp_dir().join(format!("b42-notify-up-{}", std::process::id()));
    let herdr = b42_herdr::Herdr::at(&home).unwrap();
    std::fs::create_dir_all(herdr.dir().join("herdr")).unwrap();
    std::fs::write(herdr.socket(), "").unwrap();
    let cmd = b42_inbox::HerdrNotifier::new(herdr.clone())
        .command("F-7 needs you", "Is this the bug?")
        .unwrap();
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "notification",
            "show",
            "F-7 needs you",
            "--body",
            "Is this the bug?",
            "--sound",
            "request"
        ]
    );
    let xdg = cmd
        .get_envs()
        .find(|(k, _)| *k == "XDG_CONFIG_HOME")
        .unwrap();
    assert_eq!(xdg.1.unwrap(), herdr.dir().as_os_str());
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "HERDR_SOCKET_PATH" && v.is_none())
    );
}
