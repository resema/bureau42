//! The test helper itself: it refuses a live database and drops its schema.

use b42_testdb::{TestSchema, URL_ENV};
use sqlx::{Connection, Executor, PgConnection};

async fn exists(schema: &str) -> bool {
    let mut c = PgConnection::connect(&std::env::var(URL_ENV).unwrap())
        .await
        .unwrap();
    sqlx::query_scalar("select to_regnamespace($1) is not null")
        .bind(schema)
        .fetch_one(&mut c)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_schema_is_dropped_with_the_guard() {
    let s = TestSchema::create("guard").await;
    let name = s.name.clone();
    assert!(exists(&name).await);
    drop(s);
    assert!(!exists(&name).await);
}

#[tokio::test]
async fn a_failing_test_still_drops_its_schema_with_a_transaction_open() {
    let (tx, rx) = std::sync::mpsc::channel();
    let test = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let s = TestSchema::create("fail").await;
                tx.send(s.name.clone()).unwrap();
                let mut c = PgConnection::connect(&s.url).await.unwrap();
                let mut t = c.begin().await.unwrap();
                t.execute("create table held (id int)").await.unwrap();
                panic!("the test fails");
            })
    });
    assert!(test.join().is_err());
    assert!(!exists(&rx.recv().unwrap()).await);
}

#[tokio::test]
async fn a_live_database_is_refused() {
    let base = std::env::var(URL_ENV).unwrap();
    let why = |r: Result<TestSchema, String>| r.err().expect("refused");

    let same = why(TestSchema::create_in(&base, Some(&base), "live").await);
    assert!(same.contains("same URL as B42_DATABASE_URL"), "{same}");

    // A database of our own that looks like the live one: migrated into `public`.
    let db = format!("live_like_{}", std::process::id());
    let mut admin = PgConnection::connect(&base).await.unwrap();
    admin
        .execute(format!("create database {db}").as_str())
        .await
        .unwrap();
    let url = format!("{}/{db}", base.rsplit_once('/').unwrap().0);
    let mut live = PgConnection::connect(&url).await.unwrap();
    live.execute("create table public._sqlx_migrations (version bigint)")
        .await
        .unwrap();
    let refused = TestSchema::create_in(&url, None, "live").await;
    let schemas: i64 =
        sqlx::query_scalar("select count(*) from pg_namespace where nspname like 't\\_%'")
            .fetch_one(&mut live)
            .await
            .unwrap();
    live.close().await.unwrap();
    admin
        .execute(format!("drop database {db} with (force)").as_str())
        .await
        .unwrap();

    let refused = why(refused);
    assert!(refused.contains("public schema holds"), "{refused}");
    assert_eq!(schemas, 0, "nothing was created in it");
}
