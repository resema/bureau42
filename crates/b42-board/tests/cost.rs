//! SYS-45: the cost and DB panes read Postgres (read only).

mod common;

use b42_board::cost::Outcome;
use b42_board::db::{load_cost, load_cost_line, load_db};
use b42_board::dbpane::Level;
use common::TestDb;

async fn seed(db: &TestDb) {
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    // Two features (one planned, one at shaped) and a bug.
    db.exec(
        "insert into features (repo_id, issue_number, title, state, handoff, handoff_step) \
         select id, 30, 'percent discount line', 'planned', '## State\ncut done\n', 'cut' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 31, 'gift wrapping fee', 'shaped' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 'rounding', 'done' from repos",
    )
    .await
    .unwrap();
}

/// A step run of feature `issue`, started `ago` ago.
#[allow(clippy::too_many_arguments)]
async fn feature_run(
    db: &TestDb,
    issue: i32,
    step: &str,
    hash: &str,
    status: &str,
    reason: Option<&str>,
    usage: Option<f64>,
    ago: &str,
) {
    // A run under a day old that is not running never starts before the start of today in the host's zone (as the
    // board counts it), so "today" fixtures hold at any time of day, also just after midnight.
    let zone = b42_store::heartbeat::local_zone().replace('\'', "");
    let started = if ago.contains("day") || status == "running" {
        format!("now() - interval '{ago}'")
    } else {
        format!(
            "greatest(now() - interval '{ago}', \
             (date_trunc('day', now() at time zone '{zone}') at time zone '{zone}') \
             + interval '1 second')"
        )
    };
    db.exec(&format!(
        "insert into step_runs (feature_id, step, input_hash, status, exit_reason, model, \
                tokens_in, tokens_out, cache_read, cache_write, plan_usage, wall_s, \
                transcript_path, started_at) \
         select id, '{step}', '{hash}', '{status}', {reason}, 'claude-sonnet-5-5', \
                {tokens}, {usage}, '/x/runs/1/transcript.jsonl', {started} \
         from features where issue_number = {issue}",
        reason = reason.map_or("null".to_owned(), |r| format!("'{r}'")),
        tokens = if usage.is_some() {
            "11, 1000, 300, 89"
        } else {
            "null, null, null, null"
        },
        usage = usage.map_or("null, null".to_owned(), |u| format!("{u}, 120")),
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn sys45_the_cost_pane_adds_tokens_and_pu_and_keeps_the_handoff_of_the_newest_run() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.1),
        "1 minute",
    )
    .await;
    feature_run(
        &db,
        30,
        "cut",
        "b",
        "succeeded",
        None,
        Some(0.2),
        "30 seconds",
    )
    .await;
    feature_run(
        &db,
        30,
        "shape",
        "c",
        "succeeded",
        None,
        Some(0.3),
        "40 seconds",
    )
    .await;
    feature_run(
        &db,
        31,
        "shape",
        "d",
        "failed",
        Some("agent-error"),
        Some(0.0),
        "20 seconds",
    )
    .await;
    feature_run(
        &db,
        31,
        "design",
        "e",
        "failed",
        Some("lost"),
        None,
        "10 seconds",
    )
    .await;
    feature_run(&db, 31, "check", "f", "running", None, None, "5 seconds").await;
    // An old run counts for the total and the month, not for today.
    feature_run(
        &db,
        30,
        "design",
        "g",
        "succeeded",
        None,
        Some(0.4),
        "3 days",
    )
    .await;

    let v = load_cost(&db.pool).await.unwrap();
    assert_eq!(v.all_runs, 7);
    assert!((v.all_pu - 1.0).abs() < 1e-9, "{}", v.all_pu);
    assert_eq!(v.all_features, 2);
    // Features that reached planned: feature 30, whose runs cost 0.1 + 0.2 + 0.3 + 0.4.
    let (avg, n) = v.per_feature.unwrap();
    assert_eq!(n, 1);
    assert!((avg - 1.0).abs() < 1e-9, "{avg}");

    // Newest first, each with its feature's reference and title.
    let ids: Vec<(&str, &str)> = v
        .runs
        .iter()
        .map(|r| (r.step.as_str(), r.task.as_str()))
        .collect();
    assert_eq!(ids[0], ("check", "demo F31 gift wrapping fee"));
    assert_eq!(ids[1], ("design", "demo F31 gift wrapping fee"));
    assert_eq!(v.runs[0].outcome, Outcome::Running);
    assert_eq!(v.runs[1].outcome, Outcome::Lost);
    assert_eq!(v.runs[2].outcome, Outcome::Failed("agent-error".into()));
    // Tokens are the four counters added.
    let cut_new = v
        .runs
        .iter()
        .find(|r| r.step == "cut" && r.pu == Some(0.2))
        .unwrap();
    assert_eq!(cut_new.tokens, Some(11 + 1000 + 300 + 89));
    assert_eq!(cut_new.wall_s, Some(120.0));
    assert!(cut_new.has_transcript);
    // Only the newest cut run carries the feature's cut handoff.
    assert_eq!(cut_new.handoff, "## State\ncut done\n");
    let cut_old = v
        .runs
        .iter()
        .find(|r| r.step == "cut" && r.pu == Some(0.1))
        .unwrap();
    assert_eq!(cut_old.handoff, "");
    let shape = v
        .runs
        .iter()
        .find(|r| r.step == "shape" && r.pu == Some(0.3))
        .unwrap();
    assert_eq!(
        shape.handoff, "",
        "the handoff is the cut step's, not shape's"
    );

    // Today by kind: the 3-day-old run is not in it.
    let kind = |k: &str| v.kinds.iter().find(|r| r.kind == k).unwrap();
    assert_eq!(kind("cut").count, 2);
    assert!((kind("cut").pu - 0.3).abs() < 1e-9);
    assert_eq!(kind("design").count, 1);
    assert_eq!(kind("shape").count, 2);
    assert_eq!(kind("cut").tokens, 2 * 1400);
    assert_eq!(kind("rebase").count, 0, "a kind without runs has a row");
    assert!((v.today_pu - 0.6).abs() < 1e-9, "{}", v.today_pu);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_cost_pane_of_an_empty_database_is_empty_not_an_error() {
    let db = TestDb::migrated().await;
    let v = load_cost(&db.pool).await.unwrap();
    assert!(v.runs.is_empty() && v.per_feature.is_none());
    assert_eq!((v.all_runs, v.today_pu), (0, 0.0));
    assert_eq!(v.window.used_pu, 0.0);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_cost_line_has_today_the_window_and_the_runs_in_flight() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    feature_run(
        &db,
        30,
        "shape",
        "b",
        "running",
        None,
        Some(0.07),
        "5 seconds",
    )
    .await;
    // $2.28 at $4 per pu. Without a reading the window has no share, whatever the runs used.
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.starts_with("cost  today 0.57 pu · $2.28   plan window not read   running now"),
        "{line}"
    );
    b42_testdb::seed_usage_reading(&db.pool, 23.0).await;
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.starts_with("cost  today 0.57 pu · $2.28   plan window 23 % (claude) · frees "),
        "{line}"
    );
    assert!(line.contains(" · runs wait at 85 %   "), "{line}");
    assert!(line.ends_with("running now 0.07 pu   4 data ›"), "{line}");
    db.drop().await;
}

#[tokio::test]
async fn sys45_a_feature_that_waits_on_an_open_inbox_item_is_not_stuck() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec("update features set state = 'shaped', updated_at = now() - interval '2 hours' where issue_number = 30")
        .await
        .unwrap();
    db.exec(
        "insert into inbox_items (kind, subject, title, options) \
         values ('intent', 'demo F30', 't', array['approve'])",
    )
    .await
    .unwrap();
    db.exec(
        "update features set inbox_item_id = (select max(id) from inbox_items) \
         where issue_number = 30",
    )
    .await
    .unwrap();
    let v = load_db(&db.pool).await.unwrap();
    let stuck = |v: &b42_board::dbpane::DbView| {
        v.watch
            .iter()
            .find(|w| w.label.starts_with("features"))
            .unwrap()
            .count
    };
    assert_eq!(stuck(&v), 0, "it waits for the owner");
    // Once the owner answered, the feature that did not move is stuck again.
    db.exec("update inbox_items set answer = 'approve', answered_at = now()")
        .await
        .unwrap();
    assert_eq!(stuck(&load_db(&db.pool).await.unwrap()), 1);
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_db_pane_reports_migration_size_tables_and_what_to_watch() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    b42_store::heartbeat::beat(&db.pool).await.unwrap();
    // A feature that did not move for two hours, one that did.
    db.exec("update features set state = 'shaped', updated_at = now() - interval '2 hours' where issue_number = 30")
        .await
        .unwrap();
    db.exec("update features set updated_at = now() where issue_number = 31")
        .await
        .unwrap();
    // A run running for two hours (a cut, so both shape runs below still fall today), an inbox item open for two days, a failed queue entry today.
    feature_run(&db, 31, "cut", "a", "running", None, None, "2 hours").await;
    for hash in ["b", "c"] {
        feature_run(
            &db,
            31,
            "shape",
            hash,
            "succeeded",
            None,
            Some(0.1),
            "1 minute",
        )
        .await;
    }
    db.exec(
        "insert into inbox_items (kind, subject, title, options, created_at) \
         values ('intent', 'demo F30', 't', array['approve'], now() - interval '2 days')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state, detail) \
         select id, 9, 'b', 'failed', 'conflict with main' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into feature_ids (feature_id, kind, first, count) \
         select id, 'SYS', 1, 4 from features where issue_number = 30",
    )
    .await
    .unwrap();

    let v = load_db(&db.pool).await.unwrap();
    let (version, description) = v.migration.clone().unwrap();
    assert!(version >= 20 && !description.is_empty());
    assert!(v.size_bytes > 0);
    assert!(v.heartbeat_fresh());
    let w = |label: &str| v.watch.iter().find(|w| w.label.starts_with(label)).unwrap();
    assert_eq!(
        (w("runs running").count, w("runs running").level),
        (1, Level::Warn)
    );
    assert_eq!((w("features").count, w("features").level), (1, Level::Warn));
    assert!(w("features").holds[0].starts_with("demo F30 · shaped · 2 h"));
    assert_eq!(w("inbox").count, 1);
    assert!(w("inbox").holds[0].starts_with("item 1 · intent · demo F30 · 2 d"));
    assert_eq!(w("queue").count, 1);
    assert_eq!(w("queue").holds, ["PR #9 · conflict with main"]);
    // Two shape runs of feature 31 today: one rerun.
    assert_eq!(w("reruns").count, 1);
    assert_eq!(w("reruns").holds, ["demo F31 · shape ran 2x"]);
    assert_eq!(w("reserved").holds, ["SYS 1"]);

    // Every table of the schema but the migration log, with its row count and detail.
    let names: Vec<&str> = v.tables.iter().map(|t| t.name.as_str()).collect();
    for t in [
        "bugs",
        "daemon_heartbeat",
        "decision_items",
        "feature_checks",
        "feature_ids",
        "features",
        "inbox_items",
        "queue_entries",
        "repos",
        "stories",
        "step_runs",
    ] {
        assert!(names.contains(&t), "{t} in {names:?}");
    }
    assert!(!names.contains(&"_sqlx_migrations"));
    let t = |n: &str| v.tables.iter().find(|t| t.name == n).unwrap();
    assert_eq!(t("features").rows, 2);
    assert_eq!(t("features").detail, "shaped 2");
    assert_eq!(t("step_runs").detail, "succeeded 2 · running 1");
    assert_eq!(t("inbox_items").detail, "open 1 · answered 0");
    assert_eq!(t("repos").detail, "demo");
    assert_eq!(t("queue_entries").detail, "failed 1");
    db.drop().await;
}

#[tokio::test]
async fn sys45_the_db_pane_of_an_empty_database_watches_nothing_and_has_no_heartbeat() {
    let db = TestDb::migrated().await;
    let v = load_db(&db.pool).await.unwrap();
    assert_eq!(v.heartbeat_age, None);
    assert!(v.watch.iter().all(|w| w.level == Level::Ok && w.count == 0));
    assert!(v.tables.iter().all(|t| t.rows == 0));
    db.drop().await;
}

#[tokio::test]
async fn real_usage_the_cost_line_and_pane_use_a_valid_reading_and_show_none_when_it_is_stale() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    feature_run(
        &db,
        30,
        "cut",
        "a",
        "succeeded",
        None,
        Some(0.5),
        "1 minute",
    )
    .await;
    db.exec(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at, \
             seven_day_pct, seven_day_resets_at) \
         values (now(), 42, now() + interval '2 hours', 11, now() + interval '3 days')",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window 42 % (claude) · frees "),
        "{line}"
    );
    let v = load_cost(&db.pool).await.unwrap();
    assert_eq!(v.window.claude_pct, Some(42.0));
    assert_eq!(v.window.seven_day.as_ref().map(|s| s.pct), Some(11.0));

    // The window rolled: no share is left, and the runs' 0.5 pu (20 %) does not stand in.
    db.exec(
        "update plan_usage_readings set five_hour_resets_at = now() - interval '1 minute', \
             seven_day_resets_at = now() - interval '1 minute'",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window not read   "), "{line}");
    let w = load_cost(&db.pool).await.unwrap().window;
    assert_eq!((w.claude_pct, w.frees_at, w.seven_day), (None, None, None));

    // A reading that is 31 minutes old is not shown as (claude), even before its window resets.
    db.exec(
        "update plan_usage_readings set at = now() - interval '31 minutes', \
             five_hour_resets_at = now() + interval '2 hours', \
             seven_day_resets_at = now() + interval '3 days'",
    )
    .await
    .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window not read   "), "{line}");
    // A read that failed since is shown with its reason.
    let mut conn = db.pool.acquire().await.unwrap();
    b42_store::usage::record_read_failure(&mut conn, "no claude")
        .await
        .unwrap();
    drop(conn);
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(
        line.contains("plan window unknown · runs wait, usage cannot be read: no claude   "),
        "{line}"
    );
    db.exec("delete from plan_usage_readings where read_error is not null")
        .await
        .unwrap();
    db.exec("update plan_usage_readings set at = now() - interval '29 minutes'")
        .await
        .unwrap();
    let line = load_cost_line(&db.pool).await.unwrap();
    assert!(line.contains("plan window 42 % (claude)"), "{line}");
    db.drop().await;
}
