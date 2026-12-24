use sqlx::{Executor, postgres::PgPoolOptions};
use std::process::Command;

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

#[tokio::test]
async fn sys12_b42_migrate_prints_migrated_and_exits_0() {
    let schema = format!("t_cli_{}", std::process::id());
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

    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .arg("migrate")
        .env("B42_DATABASE_URL", &url)
        .output()
        .unwrap();
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();

    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "migrated");
}

#[test]
fn sys12_b42_migrate_without_database_url_exits_1() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .arg("migrate")
        .env_remove("B42_DATABASE_URL")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.trim().lines().count(), 1, "{err}");
    assert!(err.contains("B42_DATABASE_URL"));
}

#[test]
fn sys12_b42_migrate_with_unreachable_database_exits_1() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .arg("migrate")
        .env("B42_DATABASE_URL", "postgres://x:y@127.0.0.1:1/none")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim().lines().count(),
        1
    );
}

#[test]
fn sys12_b42_reports_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("b42 "));
}

#[test]
fn sys13_b42_demo_reset_without_yes_exits_2() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["demo", "reset", "--repo", "a/b"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim().lines().count(),
        1
    );
}

#[test]
fn sys13_b42_demo_seed_unknown_number_exits_2() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["demo", "seed", "9", "--repo", "a/b", "--yes"])
        .env("B42_DEMO_REMOTE_URL", "file:///nonexistent")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// A migrated private schema holding one repo and one bug; returns the URL.
async fn schema_with_a_bug() -> (sqlx::PgPool, String, String) {
    let schema = format!("t_bug_{}", std::process::id());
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
    let pool = b42_store::connect(&url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    pool.execute("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    pool.execute(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 'Zero discount', 'recorded' from repos",
    )
    .await
    .unwrap();
    (admin, schema, url)
}

#[tokio::test]
async fn sys1_b42_bug_list_and_show() {
    let (admin, schema, url) = schema_with_a_bug().await;
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(args)
            .env("B42_DATABASE_URL", &url)
            .output()
            .unwrap()
    };
    let list = run(&["bug", "list"]);
    let json = run(&["bug", "list", "--json"]);
    let show = run(&["bug", "show", "1"]);
    let missing = run(&["bug", "show", "99"]);
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();

    assert!(list.status.success(), "{list:?}");
    assert_eq!(
        String::from_utf8_lossy(&list.stdout).trim(),
        "1\tdemo#7\trecorded\tZero discount"
    );
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v[0]["issue_number"], 7);
    assert_eq!(v[0]["state"], "recorded");
    let s = String::from_utf8_lossy(&show.stdout);
    assert!(s.contains("demo#7") && s.contains("Zero discount"), "{s}");
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn sys45_b42_cost_line_demo_prints_the_runs_tab_line() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["cost", "--line", "--demo"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "cost  today 0.95 pu · $3.80   plan window 38 % (estimate) · runs wait at 85 %   running now 0.07 pu   4 data ›"
    );
}

#[test]
fn sys45_b42_cost_line_never_fails_when_the_database_is_down() {
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["cost", "--line"])
        .env("B42_DATABASE_URL", "postgres://x:x@127.0.0.1:1/none")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("cost  unavailable"),
        "{out:?}"
    );
}
