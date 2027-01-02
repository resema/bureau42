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
            "adoptions",
            "auto_decisions",
            "auto_left",
            "auto_mode",
            "auto_undos",
            "bug_first",
            "bugs",
            "daemon_heartbeat",
            "decision_items",
            "deploy_hold",
            "deploy_offers",
            "deploys",
            "feature_checks",
            "feature_ids",
            "feature_requirements",
            "features",
            "inbox_items",
            "milestones",
            "monitor",
            "monitor_bugs",
            "pauses",
            "plan_usage_readings",
            "plan_view",
            "questions",
            "queue_entries",
            "repos",
            "requirement_heads",
            "requirements",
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

#[tokio::test]
async fn f184_an_item_of_kind_refused_with_the_one_option_ok_can_be_inserted() {
    let db = TestDb::migrated().await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options) \
         values ('refused', 'demo example.com', 't', '{ok}')",
    )
    .await
    .unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f184_the_kind_check_adds_refused_keeps_the_others_and_refuses_unknown() {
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
        "refused",
    ] {
        db.exec(&ins(kind)).await.unwrap();
    }
    assert!(db.exec(&ins("bogus")).await.is_err());
    db.drop().await;
}

/// The last migration that exists before the one of F149.
const BEFORE_ROADMAP: i64 = 41;

/// A schema as it is before the roadmap's migration, with one repository.
async fn before_roadmap() -> TestDb {
    let db = TestDb::empty().await;
    let before: Vec<_> = b42_store::MIGRATOR
        .iter()
        .filter(|m| m.version <= BEFORE_ROADMAP)
        .cloned()
        .collect();
    let old = sqlx::migrate::Migrator {
        migrations: before.into(),
        ..sqlx::migrate!("./migrations")
    };
    old.run(&db.pool).await.unwrap();
    db.exec(REPO).await.unwrap();
    db
}

/// A feature of the one repository, in `state`.
async fn feature(db: &TestDb, number: i32, state: &str) -> i64 {
    sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, state) \
         select id, $1, 't', $2 from repos returning id",
    )
    .bind(number)
    .bind(state)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn f149_a_feature_recorded_afterwards_has_no_rank_and_no_start() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let id = feature(&db, 1, "idea").await;
    let row: (bool, bool) =
        sqlx::query_as("select next_rank is null, started_at is null from features where id = $1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, (true, true));
    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "select column_name::text, data_type::text, is_nullable::text \
         from information_schema.columns \
         where table_schema = $1 and table_name = 'features' \
         and column_name in ('next_rank', 'started_at') order by column_name",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(columns.len(), 2, "{columns:?}");
    assert!(["integer", "bigint"].contains(&columns[0].1.as_str()));
    assert_eq!(columns[0].2, "YES", "next_rank is nullable");
    assert_eq!(columns[1].1, "timestamp with time zone");
    assert_eq!(columns[1].2, "YES", "started_at is nullable");
    db.drop().await;
}

#[tokio::test]
async fn f149_the_switch_starts_what_has_left_idea_has_a_pr_or_a_shape_run() {
    let db = before_roadmap().await;
    // Not started: recorded and nothing else.
    feature(&db, 1, "idea").await;
    // Started although in `idea`: a pull request, or a Shape run (sent back at T1).
    let with_pr = feature(&db, 2, "idea").await;
    sqlx::query("update features set pr_number = 7 where id = $1")
        .bind(with_pr)
        .execute(&db.pool)
        .await
        .unwrap();
    for (number, status) in [(3, "succeeded"), (4, "failed")] {
        let id = feature(&db, number, "idea").await;
        sqlx::query(
            "insert into step_runs (feature_id, step, input_hash, status) \
             values ($1, 'shape', 'h', $2)",
        )
        .bind(id)
        .bind(status)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    // Started: every state but `idea`.
    let left_idea = [
        "shaped",
        "intent-ok",
        "designed",
        "cut",
        "cut-ok",
        "planned",
        "building",
        "built",
        "accepted",
        "exception",
        "dropped",
    ];
    for (number, state) in (5..).zip(left_idea) {
        feature(&db, number, state).await;
    }

    b42_store::migrate(&db.pool).await.unwrap();

    let rows: Vec<(i32, bool, bool)> = sqlx::query_as(
        "select issue_number, started_at is not null, next_rank is null \
         from features order by issue_number",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    // (issue number, started, no rank)
    let want: Vec<(i32, bool, bool)> = (1..=15).map(|n| (n, n != 1, true)).collect();
    assert_eq!(rows, want);
    db.drop().await;
}

#[tokio::test]
async fn f149_a_sequence_gives_the_ranks_in_rising_order() {
    let db = TestDb::migrated().await;
    // Sequences that are not the key of some other column.
    let sequences: Vec<String> = sqlx::query_scalar(
        "select c.relname::text from pg_class c \
         join pg_namespace n on n.oid = c.relnamespace \
         where n.nspname = $1 and c.relkind = 'S' and not exists ( \
             select 1 from pg_depend d \
             left join pg_attribute a \
               on a.attrelid = d.refobjid and a.attnum = d.refobjsubid \
             where d.objid = c.oid and d.deptype in ('a', 'i') \
             and a.attname is distinct from 'next_rank')",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        sequences.len(),
        1,
        "one sequence for the ranks: {sequences:?}"
    );
    db.exec(REPO).await.unwrap();
    let first = feature(&db, 1, "idea").await;
    let second = feature(&db, 2, "idea").await;
    for id in [first, second] {
        sqlx::query("update features set next_rank = nextval($1::regclass) where id = $2")
            .bind(&sequences[0])
            .bind(id)
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let rising: bool = sqlx::query_scalar(
        "select a.next_rank < b.next_rank from features a, features b \
         where a.id = $1 and b.id = $2",
    )
    .bind(first)
    .bind(second)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(rising);
    db.drop().await;
}

#[tokio::test]
async fn f149_plan_view_is_one_row_of_selection_link_and_window() {
    let db = TestDb::migrated().await;
    // The migration may have made the row already; there is never a second one.
    let _ = db.exec("insert into plan_view default values").await;
    assert!(
        db.exec("insert into plan_view default values")
            .await
            .is_err()
    );
    let n: i64 = sqlx::query_scalar("select count(*) from plan_view")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let columns: Vec<String> = sqlx::query_scalar(
        "select column_name::text from information_schema.columns \
         where table_schema = $1 and table_name = 'plan_view' \
         and column_name in ('feature_id', 'link', 'open_window') \
         and is_nullable = 'YES' order by column_name",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(columns, ["feature_id", "link", "open_window"]);
    // A selected feature can be stored.
    db.exec(REPO).await.unwrap();
    let id = feature(&db, 1, "idea").await;
    sqlx::query("update plan_view set feature_id = $1")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    db.drop().await;
}

/// The default branch's requirement has no feature; a branch's has one. Its id,
/// title, text, file and, for a SYS, the StR its entry names are kept.
#[tokio::test]
async fn f149_requirements_are_kept_for_the_default_branch_and_per_feature() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let first = feature(&db, 1, "idea").await;
    let second = feature(&db, 2, "idea").await;
    for owner in [None, Some(first), Some(second)] {
        for (id, str_id) in [("StR-1", None), ("SYS-1", Some("StR-1"))] {
            sqlx::query(
                "insert into requirements \
                 (repo_id, feature_id, id, title, text, file, str_id) \
                 select id, $1, $2, 'title', 'text', 'docs/system.md', $3 from repos",
            )
            .bind(owner)
            .bind(id)
            .bind(str_id)
            .execute(&db.pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "insert into requirement_heads (repo_id, feature_id, head) \
             select id, $1, 'abc' from repos",
        )
        .bind(owner)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let n: (i64, i64) = sqlx::query_as(
        "select (select count(*) from requirements), \
         (select count(*) from requirement_heads)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(n, (6, 3));
    db.drop().await;
}

#[tokio::test]
async fn f149_rows_of_a_feature_go_with_the_feature() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let gone = feature(&db, 1, "idea").await;
    let kept = feature(&db, 2, "idea").await;
    for owner in [None, Some(gone), Some(kept)] {
        sqlx::query(
            "insert into requirements (repo_id, feature_id, id, title, text, file) \
             select id, $1, 'SYS-1', 't', 'x', 'f.md' from repos",
        )
        .bind(owner)
        .execute(&db.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into requirement_heads (repo_id, feature_id, head) \
             select id, $1, 'abc' from repos",
        )
        .bind(owner)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    for owner in [gone, kept] {
        sqlx::query(
            "insert into feature_requirements (feature_id, requirement_id) \
             values ($1, 'SYS-1')",
        )
        .bind(owner)
        .execute(&db.pool)
        .await
        .unwrap();
    }

    sqlx::query("delete from features where id = $1")
        .bind(gone)
        .execute(&db.pool)
        .await
        .unwrap();

    for table in ["requirements", "requirement_heads"] {
        let left: Vec<Option<i64>> = sqlx::query_scalar(&format!(
            "select feature_id from {table} order by feature_id nulls first"
        ))
        .fetch_all(&db.pool)
        .await
        .unwrap();
        assert_eq!(left, [None, Some(kept)], "{table}");
    }
    let left: Vec<i64> = sqlx::query_scalar("select feature_id from feature_requirements")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(left, [kept]);
    db.drop().await;
}

/// An open `intent` item.
async fn item(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options) \
         values ('intent', 'feature #1', 't', '{approve,send back}') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// A run of step `decide`, which belongs to no bug and no feature.
async fn decide_run(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "insert into step_runs (step, input_hash, status) \
         values ('decide', 'h', 'succeeded') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// A decision with every column set, about `item` and `run`; gives its number.
async fn decision(db: &TestDb, item: i64, run: i64) -> i64 {
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, \
         note, why, undo, critical, head, fingerprint, run_id, decided_at, review, \
         unmark_asked) \
         values (1, $1, 'intent', 'feature #1', 'Approve the intent?', 'approve', \
         'a note', 'it fits', 'revert the merge', true, 'abc', 'def', $2, \
         '2026-01-02 03:04:05+00', 'kept', true) \
         returning number::bigint",
    )
    .bind(item)
    .bind(run)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn f179_an_answer_is_the_owners_by_default_or_bureau42s() {
    let db = TestDb::migrated().await;
    let id = item(&db).await;
    let author = || async {
        sqlx::query_scalar::<_, String>("select answered_by from inbox_items where id = $1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap()
    };
    assert_eq!(author().await, "owner");
    db.exec("update inbox_items set answer = 'approve', answered_by = 'bureau42'")
        .await
        .unwrap();
    assert_eq!(author().await, "bureau42");
    assert!(
        db.exec("update inbox_items set answered_by = 'bogus'")
            .await
            .is_err()
    );
    db.drop().await;
}

#[tokio::test]
async fn f179_a_decide_run_has_no_owner_and_every_other_step_needs_exactly_one() {
    let db = with_bug().await;
    feature(&db, 1, "idea").await;
    // Accepted without a bug and without a feature, more than once.
    decide_run(&db).await;
    decide_run(&db).await;
    let refused = |result: Result<(), sqlx::Error>, what: &str| {
        let error = result.expect_err(what);
        let code = error.as_database_error().and_then(|e| e.code());
        assert_eq!(code.as_deref(), Some("23514"), "{what}: {error}");
    };
    for step in [
        "reproduce",
        "fix",
        "shape",
        "design",
        "cut",
        "rebase",
        "check",
        "test",
        "build",
        "resolve",
        "accept",
    ] {
        let none = format!(
            "insert into step_runs (step, input_hash, status) \
             values ('{step}', 'none', 'running')"
        );
        refused(db.exec(&none).await, &format!("{step} without owner"));
        let both = format!(
            "insert into step_runs (bug_id, feature_id, step, input_hash, status) \
             select b.id, f.id, '{step}', 'both', 'running' from bugs b, features f"
        );
        refused(db.exec(&both).await, &format!("{step} with two owners"));
    }
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'fix', 'h', 'running' from bugs",
    )
    .await
    .unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f179_auto_mode_is_one_row_of_period_times_and_list_opened() {
    let db = TestDb::migrated().await;
    let insert = "insert into auto_mode \
                  (period, on_since, ends_at, switched_off_at, list_opened_at) \
                  values (1, now(), now(), null, null)";
    // The migration may have made the row already; there is never a second one.
    let _ = db.exec(insert).await;
    assert!(db.exec(insert).await.is_err(), "one row only");
    db.exec(
        "update auto_mode set period = 2, on_since = '2026-01-01 10:00+00', \
         ends_at = '2026-01-01 18:00+00', switched_off_at = '2026-01-01 12:00+00', \
         list_opened_at = '2026-01-01 13:00+00'",
    )
    .await
    .unwrap();
    let rows: Vec<(i64, bool, bool, bool, bool)> = sqlx::query_as(
        "select period::bigint, on_since = '2026-01-01 10:00+00'::timestamptz, \
         ends_at = '2026-01-01 18:00+00'::timestamptz, \
         switched_off_at = '2026-01-01 12:00+00'::timestamptz, \
         list_opened_at = '2026-01-01 13:00+00'::timestamptz from auto_mode",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(rows, [(2, true, true, true, true)]);
    // On, never switched off, list never opened.
    db.exec("update auto_mode set switched_off_at = null, list_opened_at = null")
        .await
        .unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f179_a_decision_is_recorded_with_all_it_holds() {
    let db = TestDb::migrated().await;
    let id = item(&db).await;
    let run = decide_run(&db).await;
    let first = decision(&db, id, run).await;
    let second = decision(&db, id, run).await;
    assert!(second > first, "numbers rise: {first}, {second}");
    let texts: Vec<String> = sqlx::query_scalar(
        "select unnest(array[item_case, thing, asked, answer, note, why, undo, head, \
         fingerprint, review]) from auto_decisions where number = $1",
    )
    .bind(first)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        texts,
        [
            "intent",
            "feature #1",
            "Approve the intent?",
            "approve",
            "a note",
            "it fits",
            "revert the merge",
            "abc",
            "def",
            "kept",
        ]
    );
    let rest: (i64, i64, i64, bool, bool, bool) = sqlx::query_as(
        "select period::bigint, item_id::bigint, run_id::bigint, critical, \
         decided_at = '2026-01-02 03:04:05+00'::timestamptz, unmark_asked \
         from auto_decisions where number = $1",
    )
    .bind(first)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(rest, (1, id, run, true, true, true));
    // Undone is the other outcome; neither is one too.
    db.exec("update auto_decisions set review = 'undone'")
        .await
        .unwrap();
    db.exec("update auto_decisions set review = null")
        .await
        .unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f179_an_item_left_to_the_owner_is_stored_with_period_and_why() {
    let db = TestDb::migrated().await;
    let id = item(&db).await;
    sqlx::query("insert into auto_left (item_id, period, why) values ($1, 3, 'adds a StR')")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    let row: (i64, i64, String) =
        sqlx::query_as("select item_id::bigint, period::bigint, why from auto_left")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, (id, 3, "adds a StR".into()));
    db.drop().await;
}

#[tokio::test]
async fn run_cli_step_runs_has_the_agent_and_cost_columns() {
    let db = with_bug().await;
    let columns: Vec<(String, String)> = sqlx::query_as(
        "select column_name::text, data_type::text from information_schema.columns \
         where table_schema = $1 and table_name = 'step_runs' \
         and column_name in ('agent', 'cost_usd', 'cost_estimated') order by column_name",
    )
    .bind(&db.schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let names: Vec<&str> = columns.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["agent", "cost_estimated", "cost_usd"]);
    assert_eq!(columns[0].1, "text");
    assert_eq!(columns[1].1, "boolean");
    assert!(
        ["numeric", "double precision"].contains(&columns[2].1.as_str()),
        "{columns:?}"
    );
    // A row that names no CLI is Claude's and has no cost.
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'fix', 'h', 'running' from bugs",
    )
    .await
    .unwrap();
    let row: (String, bool) = sqlx::query_as("select agent, cost_usd is null from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(row, ("claude".to_owned(), true));
    let error = db
        .exec("update step_runs set agent = null")
        .await
        .expect_err("agent is not null");
    let code = error.as_database_error().and_then(|e| e.code());
    assert_eq!(code.as_deref(), Some("23502"), "{error}");
    db.drop().await;
}

#[tokio::test]
async fn f179_an_undo_is_stored_with_state_revert_pr_and_failure() {
    let db = TestDb::migrated().await;
    let id = item(&db).await;
    let run = decide_run(&db).await;
    let number = decision(&db, id, run).await;
    // A request: no revert pull request and no failure yet.
    sqlx::query("insert into auto_undos (decision, state) values ($1, 'requested')")
        .bind(number)
        .execute(&db.pool)
        .await
        .unwrap();
    let open: (bool, bool) =
        sqlx::query_as("select revert_pr is null, failure is null from auto_undos")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(open, (true, true));
    db.exec("update auto_undos set revert_pr = 12, failure = 'conflict'")
        .await
        .unwrap();
    let row: (i64, String, i64, String) = sqlx::query_as(
        "select decision::bigint, state, revert_pr::bigint, failure from auto_undos",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(row, (number, "requested".into(), 12, "conflict".into()));
    db.drop().await;
}

#[tokio::test]
async fn f179_a_record_stays_after_its_item_and_its_run_are_deleted() {
    let db = TestDb::migrated().await;
    let id = item(&db).await;
    let run = decide_run(&db).await;
    let number = decision(&db, id, run).await;
    for (sql, key) in [
        ("delete from inbox_items where id = $1", id),
        ("delete from step_runs where id = $1", run),
    ] {
        let gone = sqlx::query(sql).bind(key).execute(&db.pool).await.unwrap();
        assert_eq!(gone.rows_affected(), 1, "{sql}");
        let left: Vec<(i64, String, String)> =
            sqlx::query_as("select number::bigint, asked, answer from auto_decisions")
                .fetch_all(&db.pool)
                .await
                .unwrap();
        assert_eq!(
            left,
            [(number, "Approve the intent?".into(), "approve".into())],
            "{sql}"
        );
    }
    db.drop().await;
}

#[tokio::test]
async fn sys221_a_repository_has_a_bug_cap_of_two_until_written() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    let cap: i64 = sqlx::query_scalar("select bug_cap::bigint from repos")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(cap, 2);
    let error = db
        .exec("update repos set bug_cap = null")
        .await
        .expect_err("bug_cap is not null");
    let code = error.as_database_error().and_then(|e| e.code());
    assert_eq!(code.as_deref(), Some("23502"), "{error}");
    db.drop().await;
}

#[tokio::test]
async fn sys221_a_step_run_takes_no_bug_slot_by_default() {
    let db = with_bug().await;
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'fix', 'h', 'running' from bugs",
    )
    .await
    .unwrap();
    let slot: bool = sqlx::query_scalar("select bug_slot from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(!slot);
    let error = db
        .exec("update step_runs set bug_slot = null")
        .await
        .expect_err("bug_slot is not null");
    let code = error.as_database_error().and_then(|e| e.code());
    assert_eq!(code.as_deref(), Some("23502"), "{error}");
    db.drop().await;
}
