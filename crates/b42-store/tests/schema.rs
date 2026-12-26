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
            "deploy_hold",
            "deploy_offers",
            "deploys",
            "feature_checks",
            "feature_ids",
            "features",
            "inbox_items",
            "milestones",
            "monitor",
            "monitor_bugs",
            "plan_usage_readings",
            "queue_entries",
            "repos",
            "step_runs",
            "stories",
            "story_numbers",
            "stuck_things"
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
async fn sys50_milestone_state_check_and_unique_name() {
    let db = TestDb::migrated().await;
    let ins = |name: &str, state: &str| {
        format!("insert into milestones (name, demo, state) values ('{name}', 'd', '{state}')")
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

/// ADR-0020: rows written under the old names (0030) are still there after the rename.
#[tokio::test]
async fn sys12_the_rename_to_milestones_and_stories_keeps_the_rows() {
    let db = TestDb::empty().await;
    let all = sqlx::migrate!("./migrations");
    let before: Vec<_> = all.iter().filter(|m| m.version <= 30).cloned().collect();
    let old = sqlx::migrate::Migrator {
        migrations: before.into(),
        ..sqlx::migrate!("./migrations")
    };
    old.run(&db.pool).await.unwrap();
    db.exec(REPO).await.unwrap();
    for sql in [
        "insert into goals (name, demo) values ('m', 'd')",
        "insert into features (repo_id, issue_number, title, state, goal_id) \
         select r.id, 54, 't', 'building', g.id from repos r, goals g",
        "insert into slices (feature_id, slice_id, position, title, paths, spec, branch) \
         select id, 'csv', 0, 't', '{a}', 's', 'slice/54/csv' from features",
        "insert into step_runs (feature_id, slice_id, step, input_hash, status) \
         select id, 'csv', 'test', 'h', 'succeeded' from features",
        "insert into inbox_items (kind, subject, title, options) \
         values ('exception', 'feature #54 slice csv', 't', '{retry,drop}')",
    ] {
        db.exec(sql).await.unwrap();
    }

    b42_store::migrate(&db.pool).await.unwrap();

    let row: (String, String, String, String, String) = sqlx::query_as(
        "select m.name, s.story_id, s.branch, r.story_id, i.subject \
         from features f join milestones m on m.id = f.milestone_id \
         join stories s on s.feature_id = f.id \
         join step_runs r on r.feature_id = f.id, inbox_items i",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "m".into(),
            "csv".into(),
            "slice/54/csv".into(),
            "csv".into(),
            "feature #54 story csv".into()
        )
    );
    db.exec("insert into milestones (name, demo) values ('n', 'd')")
        .await
        .unwrap();
    let old_names: i64 = sqlx::query_scalar(
        "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace \
         where n.nspname = $1 and c.relname ~ 'goal|slice'",
    )
    .bind(&db.schema)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(old_names, 0);
    db.drop().await;
}

#[tokio::test]
async fn f141_an_item_of_kind_stuck_with_the_one_option_ok_can_be_inserted() {
    let db = TestDb::migrated().await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options) \
         values ('stuck', 'daemon', 't', '{ok}')",
    )
    .await
    .unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f141_the_kind_check_adds_stuck_keeps_the_others_and_refuses_unknown() {
    let db = TestDb::migrated().await;
    let ins = |kind: &str| {
        format!(
            "insert into inbox_items (kind, subject, title, options) \
             values ('{kind}', 's', 't', '{{ok}}')"
        )
    };
    for kind in [
        "intent",
        "cut",
        "question",
        "exception",
        "decision",
        "permission",
        "deploy",
        "stuck",
    ] {
        db.exec(&ins(kind)).await.unwrap();
    }
    assert!(db.exec(&ins("bogus")).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn f141_a_stuck_thing_with_a_null_since_can_be_stored() {
    let db = TestDb::migrated().await;
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options) \
         values ('stuck', 'daemon', 't', '{ok}') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into stuck_things (key, since, inbox_item_id) \
         values ('daemon', null, $1)",
    )
    .bind(item)
    .execute(&db.pool)
    .await
    .unwrap();
    let row: (String, bool, i64) =
        sqlx::query_as("select key, since is null, inbox_item_id from stuck_things")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, ("daemon".into(), true, item));
    db.drop().await;
}

#[tokio::test]
async fn f141_stuck_things_has_one_row_per_key_that_refers_to_an_inbox_item() {
    let db = TestDb::migrated().await;
    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "select column_name::text, data_type::text, is_nullable::text \
         from information_schema.columns \
         where table_schema = $1 and table_name = 'stuck_things' \
         order by ordinal_position",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let column = |name: &str, kind: &str, nullable: &str| {
        (name.to_string(), kind.to_string(), nullable.to_string())
    };
    assert_eq!(
        columns,
        [
            column("key", "text", "NO"),
            column("since", "timestamp with time zone", "YES"),
            column("inbox_item_id", "bigint", "NO"),
        ]
    );
    db.exec(
        "insert into inbox_items (kind, subject, title, options) \
         values ('stuck', 'demo#16', 't', '{ok}')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into stuck_things (key, since, inbox_item_id) \
         select 'run 1', now(), id from inbox_items",
    )
    .await
    .unwrap();
    assert!(
        db.exec(
            "insert into stuck_things (key, since, inbox_item_id) \
             select 'run 1', null, id from inbox_items",
        )
        .await
        .is_err(),
        "key is the primary key"
    );
    assert!(
        db.exec(
            "insert into stuck_things (key, since, inbox_item_id) \
             select 'run 2', now(), max(id) + 1 from inbox_items",
        )
        .await
        .is_err(),
        "inbox_item_id refers to inbox_items"
    );
    db.drop().await;
}
