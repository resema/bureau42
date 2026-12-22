//! The DB-only commands through the built binary. `queue run` is not run here:
//! it would call GitHub; the engine is tested with a fake forge in b42-queue.

use sqlx::{Executor, postgres::PgPoolOptions};
use std::process::{Command, Output};

struct Env {
    admin: sqlx::PgPool,
    schema: String,
    url: String,
}

async fn env(tag: &str) -> Env {
    let base = std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL");
    let schema = format!("t_qcli_{tag}_{}", std::process::id());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&base)
        .await
        .unwrap();
    admin
        .execute(format!("create schema {schema}").as_str())
        .await
        .unwrap();
    let url = format!("{base}?options=-csearch_path%3D{schema}");
    let e = Env { admin, schema, url };
    assert!(b42(&e, &["migrate"]).status.success());
    e
}

impl Env {
    async fn drop(self) {
        self.admin
            .execute(format!("drop schema {} cascade", self.schema).as_str())
            .await
            .unwrap();
    }
}

fn b42(e: &Env, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(args)
        .env("B42_DATABASE_URL", &e.url)
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[tokio::test]
async fn sys6_cli_repo_and_queue_add_status_cancel() {
    let e = env("a").await;
    assert!(
        b42(&e, &["repo", "add", "demo", "--github", "o/demo"])
            .status
            .success()
    );
    assert_eq!(
        b42(&e, &["repo", "add", "demo", "--github", "o/x"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        b42(&e, &["repo", "add", "bad", "--github", "nope"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(out(&b42(&e, &["repo", "list"])), "demo o/demo");

    let add = b42(&e, &["queue", "add", "demo", "7", "--branch", "fix-7"]);
    assert_eq!(add.status.code(), Some(0));
    let id = out(&add);
    assert!(id.parse::<i64>().unwrap() > 0);
    assert_eq!(
        b42(&e, &["queue", "add", "demo", "7"]).status.code(),
        Some(3)
    );
    assert_eq!(
        b42(&e, &["queue", "add", "nope", "7"]).status.code(),
        Some(2)
    );

    let st = b42(&e, &["queue", "status", "demo", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out(&st)).unwrap();
    assert_eq!(v[0]["pr"], 7);
    assert_eq!(v[0]["state"], "queued");
    assert_eq!(v[0]["branch"], "fix-7");
    assert!(v[0]["merged_sha"].is_null());
    assert_eq!(v[0]["detail"], "");

    assert_eq!(b42(&e, &["queue", "cancel", &id]).status.code(), Some(0));
    assert_eq!(b42(&e, &["queue", "cancel", &id]).status.code(), Some(3));
    assert_eq!(
        b42(&e, &["queue", "cancel", "99999"]).status.code(),
        Some(2)
    );
    assert!(out(&b42(&e, &["queue", "status", "demo"])).contains("cancelled"));
    // A cancelled PR can be queued again.
    assert_eq!(
        b42(&e, &["queue", "add", "demo", "7"]).status.code(),
        Some(0)
    );
    e.drop().await;
}

#[tokio::test]
async fn sys6_cli_run_on_empty_queue_exits_0_and_on_held_lock_exits_5() {
    let e = env("b").await;
    b42(&e, &["repo", "add", "demo", "--github", "o/demo"]);
    let run = b42(&e, &["queue", "run", "demo", "--once"]);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    assert_eq!(out(&run), "merged 0 failed 0");
    assert_eq!(
        b42(&e, &["queue", "run", "nope", "--once"]).status.code(),
        Some(2)
    );

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&e.url)
        .await
        .unwrap();
    let id: i64 = sqlx::query_scalar("select id from repos")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("select pg_advisory_lock(hashtext(current_schema() || ':queue'), $1)")
        .bind(id as i32)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        b42(&e, &["queue", "run", "demo", "--once"]).status.code(),
        Some(5)
    );
    pool.close().await;
    e.drop().await;
}
