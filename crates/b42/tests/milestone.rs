//! SYS-50, SYS-51: `b42 milestone` round trip against a private schema.

use sqlx::{Executor, postgres::PgPoolOptions};
use std::process::{Command, Output};

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

fn b42(url: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(args)
        .env("B42_DATABASE_URL", url)
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[tokio::test]
async fn sys51_b42_milestone_new_add_move_rename_list_round_trip() {
    let schema = format!("t_milestone_cli_{}", std::process::id());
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
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/r')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into features (repo_id, issue_number, title) \
         select id, n, 'f' || n from repos, generate_series(3, 4) as n",
    )
    .execute(&pool)
    .await
    .unwrap();

    let o = b42(
        &url,
        &["milestone", "new", "Invoices", "Invoices can carry a fee."],
    );
    assert!(o.status.success(), "{o:?}");
    assert_eq!(out(&o), "milestone: 1 Invoices (open)");
    assert!(
        b42(&url, &["milestone", "new", "Invoices", "x"])
            .status
            .code()
            != Some(0)
    );
    assert!(
        b42(&url, &["milestone", "new", "Reports", "Reports export."])
            .status
            .success()
    );

    let o = b42(&url, &["milestone", "add", "1", "3"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(out(&o), "milestone: feature #3 added to milestone 1");
    let again = b42(&url, &["milestone", "add", "2", "3"]);
    assert!(!again.status.success(), "a second milestone is refused");
    assert!(
        String::from_utf8_lossy(&again.stderr).contains("already in milestone"),
        "{again:?}"
    );

    let o = b42(&url, &["milestone", "move", "2", "3", "--repo", "o/r"]);
    assert!(o.status.success(), "{o:?}");
    assert!(
        b42(&url, &["milestone", "rename", "2", "Exports"])
            .status
            .success()
    );
    assert!(b42(&url, &["milestone", "add", "2", "4"]).status.success());

    let o = b42(&url, &["milestone", "list"]);
    assert_eq!(
        out(&o),
        "1\tInvoices\topen\t0\tInvoices can carry a fee.\n2\tExports\topen\t2\tReports export."
    );
    let j: serde_json::Value =
        serde_json::from_slice(&b42(&url, &["milestone", "list", "--json"]).stdout).unwrap();
    assert_eq!(j[1]["name"], "Exports");
    assert_eq!(j[1]["features"], 2);

    pool.close().await;
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();
}
