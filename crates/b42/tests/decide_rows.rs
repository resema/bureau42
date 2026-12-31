//! F179 story `decide-run`: the readers of `step_runs` and a deciding run, which has no bug
//! and no feature.

use b42_testdb::TestSchema;
use sqlx::PgPool;

struct Env {
    pool: PgPool,
    _schema: TestSchema,
}

impl Env {
    async fn new() -> Env {
        let schema = TestSchema::create("rows").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        b42_testdb::seed_usage_reading(&pool, 10.0).await;
        Env {
            pool,
            _schema: schema,
        }
    }

    /// A `decide` run started `age` ago.
    async fn decide_run(&self, hash: &str, status: &str, age: &str) -> i64 {
        sqlx::query_scalar(&format!(
            "insert into step_runs (step, input_hash, status, model, plan_usage, started_at, \
             ended_at) \
             values ('decide', '{hash}', '{status}', 'm', 0.01, now() - interval '{age}', \
             case when '{status}' = 'running' then null else now() end) returning id"
        ))
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn the_board_the_stuck_look_and_the_report_read_a_running_decide_run() {
    let e = Env::new().await;
    sqlx::raw_sql(
        "insert into repos (name, github) values ('demo', 'o/demo');
         insert into features (repo_id, issue_number, title, state)
             select id, 54, 'f', 'building' from repos;",
    )
    .execute(&e.pool)
    .await
    .unwrap();
    let id = e.decide_run("a", "running", "3 hours").await;

    let board = b42_board::db::load_board(&e.pool).await.unwrap();
    let running = board
        .running
        .iter()
        .find(|r| r.run_id == Some(id))
        .expect("the board lists the run");
    assert_eq!(running.step, "decide");

    let look = b42::stuck::look(&mut e.pool.acquire().await.unwrap())
        .await
        .unwrap();
    let text = format!("{look:?}");
    assert!(text.contains("decide step running"), "{text}");

    b42::report::run(&e.pool, None, 54).await.unwrap();
    b42_board::db::load_cost_line(&e.pool).await.unwrap();

    assert!(
        !running.reference.trim().is_empty(),
        "the board names no work for the run: {running:?}"
    );
}

#[tokio::test]
async fn the_cost_pane_names_a_decide_run() {
    let e = Env::new().await;
    let id = e.decide_run("a", "succeeded", "1 minute").await;

    let cost = b42_board::db::load_cost(&e.pool).await.unwrap();

    let row = cost.runs.iter().find(|r| r.id == id).expect("the run");
    assert_eq!(row.step, "decide");
    assert!(cost.kinds.iter().any(|k| k.kind == "decide"), "{cost:?}");
    assert!(!row.task.trim().is_empty(), "no task: {row:?}");
}

#[tokio::test]
async fn two_deciding_runs_are_not_a_rerun_on_the_db_pane() {
    let e = Env::new().await;
    e.decide_run("a", "succeeded", "0 seconds").await;
    e.decide_run("b", "succeeded", "0 seconds").await;

    let db = b42_board::db::load_db(&e.pool).await.unwrap();

    let reruns = db
        .watch
        .iter()
        .find(|w| w.label.starts_with("reruns"))
        .expect("the reruns line");
    assert_eq!(reruns.count, 0, "{reruns:?}");
}
