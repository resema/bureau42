//! F407 (SYS-211): what `b42 feature agent`, `b42 bug agent` and `--agent` store.

use b42::agent_choice::{release_on, set_bug, set_feature};
use b42_store::agent_choice::{self, Target};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};

async fn db() -> (TestSchema, PgPool) {
    let schema = TestSchema::create("agent_choice").await;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/r')")
        .execute(&pool)
        .await
        .unwrap();
    (schema, pool)
}

async fn own(pool: &PgPool, target: &Target) -> Option<String> {
    agent_choice::own(pool, target).await.unwrap()
}

#[tokio::test]
async fn f407_a_feature_a_story_and_a_bug_are_found_by_their_numbers() {
    let (_schema, pool) = db().await;
    let forge = b42::forge::FakeForge::default();
    let issue = b42::feature::recorded(&forge, "o/r", "export", &pool, None, Some("codex"))
        .await
        .unwrap();
    let n = i32::try_from(issue.number).unwrap();
    let id: i64 = sqlx::query_scalar("select id from features")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(own(&pool, &Target::Feature(id)).await.unwrap(), "codex");

    let e = set_feature(&pool, n, Some(2), None, Some("kimi")).await;
    assert!(format!("{:#}", e.unwrap_err()).contains("no story 2"));
    sqlx::query(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, \
         state, n) values ($1, 'csv', 1, 't', '{}', '{}', '', 'waiting', 2)",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let said = set_feature(&pool, n, Some(2), Some("demo"), Some("kimi"))
        .await
        .unwrap();
    assert_eq!(said, format!("agent: F{n}.2 csv runs on kimi"));
    let story = Target::Story(id, "csv".into());
    assert_eq!(own(&pool, &story).await.unwrap(), "kimi");

    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 't', 'recorded' from repos",
    )
    .execute(&pool)
    .await
    .unwrap();
    let said = set_bug(&pool, 7, Some("o/r"), Some("claude"))
        .await
        .unwrap();
    assert_eq!(said, "agent: bug demo#7 runs on claude");
    assert!(set_bug(&pool, 8, None, None).await.is_err());

    // A refused release leaves the choice as it was.
    sqlx::query("update features set state = 'dropped'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(release_on(&pool, id, "kimi").await.is_err());
    assert_eq!(own(&pool, &Target::Feature(id)).await.unwrap(), "codex");
}
