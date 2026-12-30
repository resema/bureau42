//! `b42 pause` and `b42 resume` through the built binary (SYS-170, SYS-172, SYS-173).

use b42_testdb::TestSchema;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::process::{Command, Output};

struct Env {
    pool: PgPool,
    schema: TestSchema,
}

async fn env(tag: &str) -> Env {
    let schema = TestSchema::create(&format!("pcli_{tag}")).await;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&schema.url)
        .await
        .unwrap();
    let e = Env { pool, schema };
    let migrate = b42(&e, &["migrate"]);
    assert!(migrate.status.success(), "{migrate:?}");
    e
}

impl Env {
    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

/// The login name of the user who runs the test, if the host knows one.
fn login() -> Option<String> {
    let o = Command::new("id").arg("-un").output().unwrap();
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
}

fn command(e: &Env, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
    c.args(args).env("B42_DATABASE_URL", &e.schema.url);
    match login() {
        Some(name) => c.env("USER", &name).env("LOGNAME", &name),
        None => c.env_remove("USER").env_remove("LOGNAME"),
    };
    c
}

fn b42(e: &Env, args: &[&str]) -> Output {
    command(e, args).output().unwrap()
}

fn ok(e: &Env, args: &[&str]) -> Output {
    let o = b42(e, args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    o
}

fn who() -> String {
    login().unwrap_or_else(|| "unknown".into())
}

/// A row of `pauses`, without its times.
#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Row {
    paused_by: String,
    paused_via: String,
    note: Option<String>,
    ended: bool,
    resumed_by: Option<String>,
    resumed_via: Option<String>,
}

async fn rows(e: &Env) -> Vec<Row> {
    sqlx::query_as(
        "select paused_by, paused_via, note, resumed_at is not null as ended, \
         resumed_by, resumed_via from pauses order by id",
    )
    .fetch_all(&e.pool)
    .await
    .unwrap()
}

fn open(note: Option<&str>) -> Row {
    Row {
        paused_by: who(),
        paused_via: "cli".into(),
        note: note.map(Into::into),
        ended: false,
        resumed_by: None,
        resumed_via: None,
    }
}

#[tokio::test]
async fn sys170_cli_pause_keeps_the_login_name_cli_and_the_note() {
    let e = env("a").await;
    ok(&e, &["pause", "--note", "  weekly window at 98 %  "]);
    assert_eq!(rows(&e).await, [open(Some("weekly window at 98 %"))]);
    let recent: bool = sqlx::query_scalar(
        "select paused_at between now() - interval '5 minutes' and clock_timestamp() \
         from pauses",
    )
    .fetch_one(&e.pool)
    .await
    .unwrap();
    assert!(recent);
    e.drop().await;
}

#[tokio::test]
async fn sys170_cli_a_second_pause_keeps_since_and_replaces_only_a_given_note() {
    let e = env("b").await;
    ok(&e, &["pause"]);
    assert_eq!(rows(&e).await, [open(None)]);
    let since = || async {
        sqlx::query_scalar::<_, String>("select paused_at::text from pauses")
            .fetch_one(&e.pool)
            .await
            .unwrap()
    };
    let first = since().await;

    ok(&e, &["pause", "--note", "why"]);
    assert_eq!(rows(&e).await, [open(Some("why"))]);
    ok(&e, &["pause"]);
    assert_eq!(rows(&e).await, [open(Some("why"))]);
    assert_eq!(since().await, first);
    e.drop().await;
}

#[tokio::test]
async fn sys172_cli_resume_ends_the_pause_with_the_login_name_and_cli() {
    let e = env("c").await;
    ok(&e, &["pause", "--note", "why"]);
    ok(&e, &["resume"]);
    assert_eq!(
        rows(&e).await,
        [Row {
            ended: true,
            resumed_by: Some(who()),
            resumed_via: Some("cli".into()),
            ..open(Some("why"))
        }]
    );
    e.drop().await;
}

#[tokio::test]
async fn sys172_cli_resume_while_not_paused_says_so_and_exits_0() {
    let e = env("d").await;
    let o = ok(&e, &["resume"]);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
    .to_lowercase();
    assert!(said.contains("not paused"), "{said}");
    assert_eq!(rows(&e).await, []);
    e.drop().await;
}

#[tokio::test]
async fn sys170_cli_without_a_login_name_in_the_environment_still_names_who() {
    let e = env("e").await;
    let o = command(&e, &["pause"])
        .env_remove("USER")
        .env_remove("LOGNAME")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let by: String = sqlx::query_scalar("select paused_by from pauses")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert!(by == "unknown" || Some(&by) == login().as_ref(), "{by:?}");
    e.drop().await;
}
