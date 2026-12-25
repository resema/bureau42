mod common;
use common::TestDb;

const REPO: &str = "insert into repos (name, github) values ('r', 'o/r')";
const BUG: &str = "insert into bugs (repo_id, issue_number, title, state) \
                   select id, 1, 't', 'recorded' from repos";

async fn with_bug() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    db
}

#[tokio::test]
async fn sys12_migrations_create_all_tables() {
    let db = TestDb::migrated().await;
    let names: Vec<String> = sqlx::query_scalar(
        "select table_name::text from information_schema.tables \
         where table_schema = $1 and table_name <> '_sqlx_migrations' \
         order by 1",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        names,
        [
            "accepts",
            "bugs",
            "daemon_heartbeat",
            "decision_items",
            "feature_checks",
            "feature_ids",
            "features",
            "goals",
            "inbox_items",
            "plan_usage_readings",
            "queue_entries",
            "repos",
            "slices",
            "step_runs"
        ]
    );
    db.drop().await;
}

#[tokio::test]
async fn sys12_migrations_are_idempotent() {
    let db = TestDb::migrated().await;
    b42_store::migrate(&db.pool).await.unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from _sqlx_migrations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, b42_store::MIGRATOR.migrations.len() as i64);
    db.drop().await;
}

#[tokio::test]
async fn sys12_repo_name_is_unique() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    assert!(db.exec(REPO).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys12_bug_state_check_rejects_unknown_state() {
    let db = with_bug().await;
    let bad = "insert into bugs (repo_id, issue_number, title, state) \
               select id, 2, 't', 'bogus' from repos";
    assert!(db.exec(bad).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys12_bug_issue_number_is_unique_per_repo() {
    let db = with_bug().await;
    assert!(db.exec(BUG).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys12_step_run_step_and_status_checks_reject_bad_values() {
    let db = with_bug().await;
    let ins = |step: &str, status: &str| {
        format!(
            "insert into step_runs (bug_id, step, input_hash, status) \
             select id, '{step}', 'h', '{status}' from bugs"
        )
    };
    assert!(db.exec(&ins("deploy", "running")).await.is_err());
    assert!(db.exec(&ins("fix", "paused")).await.is_err());
    assert!(db.exec(&ins("fix", "running")).await.is_ok());
    db.drop().await;
}

#[tokio::test]
async fn sys9_step_run_rejects_second_run_with_same_input() {
    let db = with_bug().await;
    let ins = |hash: &str| {
        format!(
            "insert into step_runs (bug_id, step, input_hash, status) \
             select id, 'fix', '{hash}', 'failed' from bugs"
        )
    };
    db.exec(&ins("a")).await.unwrap();
    assert!(db.exec(&ins("a")).await.is_err());
    db.exec(&ins("b")).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn sys12_queue_state_check_rejects_unknown_state() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let bad = "insert into queue_entries (repo_id, pr_number, branch, state) \
               select id, 1, 'b', 'bogus' from repos";
    assert!(db.exec(bad).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys12_queue_allows_new_entry_after_merge_but_not_while_open() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let ins = |state: &str| {
        format!(
            "insert into queue_entries (repo_id, pr_number, branch, state) \
             select id, 7, 'b', '{state}' from repos"
        )
    };
    db.exec(&ins("queued")).await.unwrap();
    assert!(db.exec(&ins("queued")).await.is_err());
    assert!(db.exec(&ins("checking")).await.is_err());
    db.exec("update queue_entries set state = 'merged'")
        .await
        .unwrap();
    db.exec(&ins("queued")).await.unwrap();
    // final states may repeat
    db.exec(&ins("failed")).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn sys12_inbox_kind_check_rejects_unknown_kind() {
    let db = TestDb::migrated().await;
    let bad = "insert into inbox_items (kind, subject, title, options) \
               values ('bogus', 's', 't', '{a,b}')";
    assert!(db.exec(bad).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys12_inbox_rejects_answer_that_is_not_an_option() {
    let db = TestDb::migrated().await;
    let ins = |answer: &str| {
        format!(
            "insert into inbox_items (kind, subject, title, options, answer) \
             values ('question', 'bug #12', 't', '{{yes,no}}', {answer})"
        )
    };
    assert!(db.exec(&ins("'maybe'")).await.is_err());
    db.exec(&ins("'yes'")).await.unwrap();
    db.exec(&ins("null")).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn u3_heartbeat_is_one_row_that_each_pass_moves() {
    use b42_store::heartbeat;
    let db = TestDb::migrated().await;
    assert_eq!(heartbeat::read(&db.pool).await.unwrap(), None);
    let at = heartbeat::beat(&db.pool).await.unwrap();
    assert_eq!(at.len(), 5, "{at}");
    heartbeat::beat(&db.pool).await.unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from daemon_heartbeat")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let h = heartbeat::read(&db.pool).await.unwrap().unwrap();
    assert!(h.fresh() && h.at.len() == 5, "{h:?}");
    assert!(
        db.exec("insert into daemon_heartbeat (id, at) values (2, now())")
            .await
            .is_err()
    );
    db.drop().await;
}

#[test]
fn u3_a_heartbeat_is_stale_from_two_passes_on() {
    use b42_store::heartbeat::{PASS_EVERY, is_fresh};
    let pass = PASS_EVERY.as_secs_f64();
    assert!(is_fresh(0.0));
    assert!(is_fresh(2.0 * pass - 0.1));
    assert!(!is_fresh(2.0 * pass));
    assert!(!is_fresh(600.0));
}

#[tokio::test]
async fn u3_the_heartbeat_time_uses_a_known_zone_and_falls_back_to_utc() {
    let db = TestDb::migrated().await;
    let at = |zone: &'static str| {
        let pool = db.pool.clone();
        async move {
            let (got, want): (String, String) = sqlx::query_as(
                "select to_char(now() at time zone coalesce((select name from \
                 pg_timezone_names where name = $1), 'UTC'), 'HH24:MI'), \
                 to_char(now() at time zone $2, 'HH24:MI')",
            )
            .bind(zone)
            .bind(if zone == "Not/AZone" { "UTC" } else { zone })
            .fetch_one(&pool)
            .await
            .unwrap();
            (got, want)
        }
    };
    let (got, want) = at("Asia/Tokyo").await;
    assert_eq!(got, want);
    let (got, want) = at("Not/AZone").await;
    assert_eq!(got, want, "an unknown zone shows UTC instead of failing");
    db.drop().await;
}

#[tokio::test]
async fn perm_the_kind_check_takes_permission_and_decision_but_not_others() {
    let db = TestDb::migrated().await;
    let ins = |kind: &str| {
        format!(
            "insert into inbox_items (kind, subject, title, options) \
             values ('{kind}', 'run 1', 't', '{{allow,deny}}')"
        )
    };
    for kind in [
        "intent",
        "cut",
        "question",
        "exception",
        "decision",
        "permission",
    ] {
        db.exec(&ins(kind)).await.unwrap();
    }
    assert!(db.exec(&ins("bogus")).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys50_goal_state_check_and_unique_name() {
    let db = TestDb::migrated().await;
    let ins = |name: &str, state: &str| {
        format!("insert into goals (name, demo, state) values ('{name}', 'd', '{state}')")
    };
    db.exec(&ins("a", "open")).await.unwrap();
    db.exec(&ins("b", "closed")).await.unwrap();
    assert!(db.exec(&ins("c", "bogus")).await.is_err());
    assert!(db.exec(&ins("a", "open")).await.is_err(), "name is unique");
    assert!(
        db.exec(&ins(" ", "open")).await.is_err(),
        "name is not blank"
    );
    db.drop().await;
}

#[tokio::test]
async fn sys48_feature_state_check_knows_accepted_not_a_resume_state() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let ins = |n: i32, state: &str, resume: &str| {
        format!(
            "insert into features (repo_id, issue_number, title, state, resume_state) \
             select id, {n}, 't', '{state}', {resume} from repos"
        )
    };
    db.exec(&ins(1, "accepted", "null")).await.unwrap();
    assert!(db.exec(&ins(2, "done", "null")).await.is_err());
    assert!(
        db.exec(&ins(3, "exception", "'accepted'")).await.is_err(),
        "accepted is never a resume state"
    );
    db.drop().await;
}
