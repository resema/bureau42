//! SYS-50, SYS-51: `b42 milestone` round trip against a private schema.

use b42_testdb::TestSchema;
use sqlx::postgres::PgPoolOptions;
use std::process::{Command, Output};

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
    let schema = TestSchema::create("milestone_cli").await;
    let url = schema.url.clone();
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
    assert_eq!(out(&o), "milestone: M1 Invoices (open)");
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
    assert_eq!(out(&o), "milestone: F3 added to M1");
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
        "M1\tInvoices\topen\t0\tInvoices can carry a fee.\nM2\tExports\topen\t2\tReports export."
    );
    let j: serde_json::Value =
        serde_json::from_slice(&b42(&url, &["milestone", "list", "--json"]).stdout).unwrap();
    assert_eq!(j[1]["name"], "Exports");
    assert_eq!(j[1]["features"], 2);

    pool.close().await;
}

/// A migrated schema with the repositories `demo` and `other`, the milestone M1
/// and in it the feature F3 of both.
async fn two_f3_in_m1(name: &str) -> (TestSchema, sqlx::PgPool) {
    let schema = TestSchema::create(name).await;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    for sql in [
        "insert into repos (name, github) values ('demo', 'o/demo'), ('other', 'o/other')",
        "insert into milestones (name, demo) values ('Invoices', 'Fees.')",
        "insert into features (repo_id, issue_number, title, milestone_id) \
         select r.id, 3, 't', m.id from repos r, milestones m order by r.id",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    (schema, pool)
}

/// The repositories whose feature is in a milestone.
async fn in_a_milestone(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "select r.name from features f join repos r on r.id = f.repo_id \
         where f.milestone_id is not null order by r.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The command fails, says why and leaves every milestone link.
async fn refused(url: &str, pool: &sqlx::PgPool, args: &[&str], why: &str) {
    let before = in_a_milestone(pool).await;
    let o = b42(url, args);
    assert!(!o.status.success(), "{args:?}: {o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains(why),
        "{args:?}: {o:?}"
    );
    assert_eq!(in_a_milestone(pool).await, before, "{args:?}");
}

#[tokio::test]
async fn f149_b42_milestone_remove_takes_a_feature_out_of_its_milestone() {
    let (schema, pool) = two_f3_in_m1("milestone_remove").await;
    let url = schema.url.clone();

    refused(&url, &pool, &["milestone", "remove", "F3"], "pass --repo").await;

    let o = b42(&url, &["milestone", "remove", "F3", "--repo", "o/other"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(in_a_milestone(&pool).await, ["demo"]);

    let o = b42(&url, &["milestone", "remove", "3", "--repo", "demo"]);
    assert!(o.status.success(), "{o:?}");
    assert!(in_a_milestone(&pool).await.is_empty());

    pool.close().await;
}

#[tokio::test]
async fn f149_b42_milestone_remove_refuses_and_changes_nothing() {
    let (schema, pool) = two_f3_in_m1("milestone_refuse").await;
    let url = schema.url.clone();
    for sql in [
        "update features set state = 'accepted' \
         where repo_id = (select id from repos where name = 'demo')",
        "update features set milestone_id = null \
         where repo_id = (select id from repos where name = 'other')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }

    refused(
        &url,
        &pool,
        &["milestone", "remove", "F3", "--repo", "demo"],
        "demo F3 is accepted; its milestone cannot change",
    )
    .await;
    refused(
        &url,
        &pool,
        &["milestone", "remove", "F3", "--repo", "other"],
        "other F3 has no milestone",
    )
    .await;
    refused(
        &url,
        &pool,
        &["milestone", "remove", "F99"],
        "no feature with issue number 99",
    )
    .await;

    pool.close().await;
}
