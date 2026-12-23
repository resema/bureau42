//! `b42 inbox` through the built binary, one private schema per test.

use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

struct Env {
    admin: PgPool,
    schema: String,
    url: String,
}

impl Env {
    async fn new() -> Env {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let schema = format!("t_inbox_{}_{}", std::process::id(), n);
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&base_url())
            .await
            .unwrap();
        admin
            .execute(format!("create schema {schema}").as_str())
            .await
            .unwrap();
        let url = format!("{}?options=-csearch_path%3D{schema}", base_url());
        let env = Env { admin, schema, url };
        assert!(env.b42(&["migrate"]).status.success());
        env
    }

    fn b42(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(args)
            .env("B42_DATABASE_URL", &self.url)
            .env(
                "B42_HOME",
                std::env::temp_dir().join("b42-inbox-test-no-herdr"),
            )
            .output()
            .unwrap()
    }

    fn add(&self, kind: &str, subject: &str, title: &str, options: &[&str]) -> i64 {
        let mut args = vec![
            "inbox",
            "add",
            "--kind",
            kind,
            "--subject",
            subject,
            "--title",
            title,
        ];
        for o in options {
            args.extend(["--option", o]);
        }
        let out = self.b42(&args);
        assert!(out.status.success(), "{out:?}");
        out_str(&out).trim().parse().unwrap()
    }

    async fn drop(self) {
        self.admin
            .execute(format!("drop schema {} cascade", self.schema).as_str())
            .await
            .unwrap();
    }
}

fn out_str(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn code(o: &Output) -> Option<i32> {
    o.status.code()
}

#[tokio::test]
async fn sys10_add_prints_id_and_list_shows_item() {
    let e = Env::new().await;
    let id = e.add("question", "F-7", "Is this the bug?", &["yes", "no"]);
    assert!(id > 0);
    let out = e.b42(&["inbox", "list"]);
    assert_eq!(
        out_str(&out),
        format!("#{id} [question] F-7 Is this the bug?\n")
    );
    e.drop().await;
}

#[tokio::test]
async fn sys10_add_rejects_invalid_input_with_exit_2() {
    let e = Env::new().await;
    let base = ["inbox", "add", "--subject", "s", "--title", "t"];
    let cases: Vec<Vec<&str>> = vec![
        [
            &base[..],
            &["--kind", "nope", "--option", "a", "--option", "b"],
        ]
        .concat(),
        [&base[..], &["--kind", "intent", "--option", "a"]].concat(),
        [&base[..], &["--kind", "cut"]].concat(),
        [&base[..], &["--kind", "exception"]].concat(),
        vec![
            "inbox",
            "add",
            "--kind",
            "exception",
            "--subject",
            "",
            "--title",
            "t",
            "--option",
            "retry",
        ],
    ];
    for args in cases {
        let out = e.b42(&args);
        assert_eq!(code(&out), Some(2), "{args:?}: {out:?}");
    }
    assert_eq!(out_str(&e.b42(&["inbox", "list"])), "");
    e.drop().await;
}

#[tokio::test]
async fn sys8_exception_needs_one_option_only() {
    let e = Env::new().await;
    let id = e.add("exception", "F-7", "CI red after retry", &["retry"]);
    let out = e.b42(&["inbox", "answer", &id.to_string(), "retry"]);
    assert_eq!(code(&out), Some(0));
    e.drop().await;
}

#[tokio::test]
async fn sys10_list_orders_by_kind_then_id() {
    let e = Env::new().await;
    let q = e.add("question", "a", "q1", &["x", "y"]);
    let x = e.add("exception", "a", "x1", &["retry", "drop"]);
    let c = e.add("cut", "a", "c1", &["x", "y"]);
    let i2 = e.add("intent", "a", "i1", &["x", "y"]);
    let i1 = e.add("intent", "a", "i2", &["x", "y"]);
    let out = e.b42(&["inbox", "list"]);
    let ids: Vec<i64> = out_str(&out)
        .lines()
        .map(|l| l[1..l.find(' ').unwrap()].parse().unwrap())
        .collect();
    assert_eq!(ids, vec![i2, i1, c, x, q]);
    e.drop().await;
}

#[tokio::test]
async fn sys10_list_json_has_the_documented_keys() {
    let e = Env::new().await;
    let id = e.add("cut", "F-1", "Cut it?", &["cut", "keep"]);
    e.b42(&["inbox", "answer", &id.to_string(), "keep"]);
    let open = e.b42(&["inbox", "list", "--json"]);
    assert_eq!(out_str(&open).trim(), "[]");
    let all = e.b42(&["inbox", "list", "--all", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out_str(&all)).unwrap();
    let item = &v[0];
    let mut keys: Vec<_> = item.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "answer",
            "answered_at",
            "body",
            "created_at",
            "id",
            "kind",
            "note",
            "options",
            "subject",
            "title"
        ]
    );
    assert_eq!(item["id"], id);
    assert_eq!(item["body"], "");
    assert_eq!(item["options"], serde_json::json!(["cut", "keep"]));
    assert_eq!(item["answer"], "keep");
    assert!(item["answered_at"].as_str().unwrap().ends_with('Z'));
    assert!(item["created_at"].as_str().unwrap().contains('T'));
    e.drop().await;
}

#[tokio::test]
async fn sys10_list_all_includes_answered_items() {
    let e = Env::new().await;
    let id = e.add("cut", "F", "t", &["a", "b"]);
    e.b42(&["inbox", "answer", &id.to_string(), "a"]);
    assert_eq!(out_str(&e.b42(&["inbox", "list"])), "");
    assert_eq!(
        out_str(&e.b42(&["inbox", "list", "--all"])).lines().count(),
        1
    );
    e.drop().await;
}

#[tokio::test]
async fn sys10_answer_exit_codes() {
    let e = Env::new().await;
    let id = e.add("intent", "F", "t", &["a", "b"]).to_string();
    assert_eq!(code(&e.b42(&["inbox", "answer", &id, "zzz"])), Some(2));
    assert_eq!(code(&e.b42(&["inbox", "answer", "999999", "a"])), Some(4));
    assert_eq!(code(&e.b42(&["inbox", "answer", &id, "a"])), Some(0));
    assert_eq!(code(&e.b42(&["inbox", "answer", &id, "b"])), Some(3));
    let all = out_str(&e.b42(&["inbox", "list", "--all", "--json"]));
    let v: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(v[0]["answer"], "a");
    e.drop().await;
}

#[tokio::test]
async fn sys10_answer_is_race_safe() {
    let e = Env::new().await;
    let id = e.add("intent", "F", "t", &["a", "b", "c", "d"]).to_string();
    let url = e.url.clone();
    let handles: Vec<_> = ["a", "b", "c", "d", "a", "b", "c", "d"]
        .into_iter()
        .map(|opt| {
            let (url, id) = (url.clone(), id.clone());
            std::thread::spawn(move || {
                let out = Command::new(env!("CARGO_BIN_EXE_b42"))
                    .args(["inbox", "answer", &id, opt])
                    .env("B42_DATABASE_URL", url)
                    .output()
                    .unwrap();
                (opt, out.status.code())
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let winners: Vec<_> = results.iter().filter(|r| r.1 == Some(0)).collect();
    assert_eq!(winners.len(), 1, "{results:?}");
    assert!(
        results
            .iter()
            .filter(|r| r.1 != Some(0))
            .all(|r| r.1 == Some(3))
    );
    let all = out_str(&e.b42(&["inbox", "list", "--all", "--json"]));
    let v: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(v[0]["answer"], winners[0].0);
    e.drop().await;
}

#[tokio::test]
async fn sys10_batch_groups_by_subject() {
    let e = Env::new().await;
    assert_eq!(out_str(&e.b42(&["inbox", "batch"])), "# Inbox: 0 open\n");
    let b = e.add("question", "beta", "Second", &["x", "y"]);
    let a = e.add("intent", "alpha", "First", &["go", "stop"]);
    let a2 = e.add("exception", "alpha", "Stuck", &["retry"]);
    let out = out_str(&e.b42(&["inbox", "batch"]));
    assert_eq!(
        out,
        format!(
            "# Inbox: 3 open\n\n## alpha\n- #{a} [intent] First — go | stop\n\
             - #{a2} [exception] Stuck — retry\n\n## beta\n- #{b} [question] Second — x | y\n"
        )
    );
    e.drop().await;
}

#[tokio::test]
async fn sys10_tui_render_once_is_plain_text_with_header_marker_footer() {
    let e = Env::new().await;
    let q = e.add("question", "F", "Later", &["x", "y"]);
    let i = e.add("intent", "F", "Sooner", &["x", "y"]);
    let out = e.b42(&["inbox", "tui", "--render-once"]);
    assert!(out.status.success(), "{out:?}");
    let text = out_str(&out);
    assert!(!text.contains('\x1b'), "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 24);
    assert!(lines[0].contains("Inbox — 2 open"));
    assert!(lines[1].starts_with(&format!("> #{i} ")), "{text}");
    assert!(lines[1].contains("Sooner"));
    assert!(lines[2].starts_with(&format!("  #{q} ")));
    assert!(lines[23].contains("j/k move · enter answer · q quit"));
    e.drop().await;
}

#[tokio::test]
async fn sys10_tui_render_once_empty_says_nothing_needs_you() {
    let e = Env::new().await;
    let out = e.b42(&[
        "inbox",
        "tui",
        "--render-once",
        "--width",
        "40",
        "--height",
        "6",
    ]);
    let text = out_str(&out);
    assert!(text.contains("Inbox — 0 open"));
    assert!(text.contains("Nothing needs you."));
    assert_eq!(text.lines().count(), 6);
    e.drop().await;
}

#[tokio::test]
async fn sys20_send_back_without_a_note_is_refused_with_exit_2() {
    let e = Env::new().await;
    let id = e
        .add(
            "intent",
            "feature #3",
            "t",
            &["approve", "send back", "drop"],
        )
        .to_string();
    assert_eq!(
        code(&e.b42(&["inbox", "answer", &id, "send back"])),
        Some(2)
    );
    // A blank note is no note.
    let blank = ["inbox", "answer", &id, "send back", "--note", "  "];
    assert_eq!(code(&e.b42(&blank)), Some(2));
    // Nothing was written: the item is still open.
    assert_eq!(out_str(&e.b42(&["inbox", "list"])).lines().count(), 1);
    e.drop().await;
}

#[tokio::test]
async fn sys20_an_answer_keeps_its_note() {
    let e = Env::new().await;
    let id = e
        .add(
            "intent",
            "feature #3",
            "t",
            &["approve", "send back", "drop"],
        )
        .to_string();
    let args = ["inbox", "answer", &id, "send back", "--note", "Also TSV"];
    assert_eq!(code(&e.b42(&args)), Some(0));
    let all = out_str(&e.b42(&["inbox", "list", "--all", "--json"]));
    let v: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(
        (v[0]["answer"].as_str(), v[0]["note"].as_str()),
        (Some("send back"), Some("Also TSV"))
    );

    // `approve` takes a note too, but does not need one.
    let id = e
        .add(
            "intent",
            "feature #4",
            "t",
            &["approve", "send back", "drop"],
        )
        .to_string();
    assert_eq!(code(&e.b42(&["inbox", "answer", &id, "approve"])), Some(0));
    e.drop().await;
}
