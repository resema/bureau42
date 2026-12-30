mod common;
use common::TestDb;

const REPO: &str = "insert into repos (name, github) values ('r', 'o/r')";
const BUG: &str = "insert into bugs (repo_id, issue_number, title, state) \
                   select id, 1, 't', 'recorded' from repos";

async fn run(db: &TestDb, hash: &str, pu: Option<f64>, hours_ago: f64) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage, started_at) \
         select id, 'fix', $1, 'succeeded', $2, now() - make_interval(secs => $3) from bugs",
    )
    .bind(hash)
    .bind(pu)
    .bind(hours_ago * 3600.0)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn sys38_window_sums_runs_of_the_last_five_hours() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert_eq!((w.used_pu, w.frees_at.is_none()), (0.0, true));
    assert!(!w.held());

    run(&db, "a", Some(1.0), 6.0).await; // outside the window
    run(&db, "b", Some(0.9), 4.0).await;
    run(&db, "c", Some(0.8), 1.0).await;
    run(&db, "d", None, 0.1).await; // in flight: no usage yet
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert!((w.used_pu - 1.7).abs() < 1e-9, "{w:?}");
    // The sum is not the usage of the window: no share is known from it and nothing frees.
    assert_eq!((w.source, w.claude_pct), (Source::Unread, None));
    assert!(w.share().is_nan() && w.frees_at.is_none(), "{w:?}");
    assert!(guard(&db, 2.0, "fix").await.held());
    // With a reading, the reading decides, whatever the runs add up to.
    read(&db, 10.0).await;
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert!((w.used_pu - 1.7).abs() < 1e-9, "{w:?}");
    assert_eq!((w.share(), w.held()), (0.1, false));
    let at = w.frees_at.expect("the reading's reset time");
    assert_eq!(at.len(), 5, "{at}");
    db.drop().await;
}

fn now_plus(secs: i64) -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + secs
}

/// Record a reading of `pct` percent taken now, its window an hour from its reset.
async fn read(db: &TestDb, pct: f64) {
    let now = db_now(db).await;
    let r = reading(now, Some((pct, now + 3600)), None);
    record_reading(&db.pool, None, &r).await.unwrap();
}

/// The database's clock. A container's clock can lag behind the host's after a sleep, so a test
/// with a margin of a minute must not mix the two.
async fn db_now(db: &TestDb) -> i64 {
    sqlx::query_scalar("select extract(epoch from now())::bigint")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

fn reading(at: i64, five: Option<(f64, i64)>, seven: Option<(f64, i64)>) -> Reading {
    let l = |(pct, resets_at)| RawLimit { pct, resets_at };
    Reading {
        at,
        five_hour: five.map(l),
        seven_day: seven.map(l),
    }
}

use b42_store::usage::{
    FALLBACK_RUN_PU, Guard, IN_FLIGHT_MINUTES, RawLimit, Reading, Source, read_due,
    record_read_failure, record_reading,
};

#[tokio::test]
async fn real_usage_a_valid_reading_gives_the_share_and_holds_from_85_percent() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    // No reading: no share, and no run starts.
    run(&db, "a", Some(0.5), 1.0).await;
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.claude_pct), (Source::Unread, None));
    assert_eq!(w.seven_day, None);
    assert!(guard(&db, 2.5, "fix").await.held());

    // 42 % from Claude, with the seven day window; the runs add up to 20 %.
    let r = reading(
        now_plus(-60),
        Some((42.0, now_plus(3600))),
        Some((11.0, now_plus(86_400))),
    );
    record_reading(&db.pool, None, &r).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!(
        (w.source, w.claude_pct, w.held()),
        (Source::Claude, Some(42.0), false)
    );
    assert_eq!(w.frees_at.as_deref().map(str::len), Some(5));
    assert_eq!(w.seven_day.unwrap().pct, 11.0);

    // A newer reading at 85 % holds, however little the runs add up to.
    let r = reading(now_plus(-10), Some((85.0, now_plus(3600))), None);
    record_reading(&db.pool, None, &r).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.held()), (Source::Claude, true));
    assert!(
        (w.used_pu - 0.5).abs() < 1e-9,
        "the runs' sum is kept: {w:?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn real_usage_a_reading_after_its_reset_is_no_reading() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    run(&db, "a", Some(0.1), 1.0).await; // 4 % of the window: must not stand in for it
    let r = reading(
        now_plus(-7200),
        Some((10.0, now_plus(-5))),
        Some((20.0, now_plus(-5))),
    );
    record_reading(&db.pool, None, &r).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.claude_pct), (Source::Unread, None));
    assert!(w.share().is_nan() && w.frees_at.is_none(), "{w:?}");
    assert_eq!(w.seven_day, None);
    assert!(guard(&db, 2.5, "fix").await.held());
    db.drop().await;
}

#[tokio::test]
async fn real_usage_a_reading_with_only_seven_day_leaves_the_five_hour_unread() {
    let db = TestDb::migrated().await;
    let r = reading(now_plus(-5), None, Some((70.0, now_plus(86_400))));
    record_reading(&db.pool, None, &r).await.unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.claude_pct), (Source::Unread, None));
    assert_eq!(w.seven_day.unwrap().pct, 70.0);
    db.drop().await;
}

#[tokio::test]
async fn real_usage_a_reading_expires_after_30_minutes_without_a_new_one() {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    run(&db, "a", Some(0.5), 1.0).await; // 20 % of the window
    let minutes = b42_store::usage::READING_TTL_MINUTES as i64;
    assert_eq!(minutes, 30);
    let now = db_now(&db).await;
    let r = |age_min: i64| {
        reading(
            now - age_min * 60,
            Some((90.0, now + 3600)),
            Some((50.0, now + 86_400)),
        )
    };
    record_reading(&db.pool, None, &r(minutes - 1))
        .await
        .unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.claude_pct), (Source::Claude, Some(90.0)));
    assert!(w.seven_day.is_some());

    db.exec("delete from plan_usage_readings").await.unwrap();
    record_reading(&db.pool, None, &r(minutes + 1))
        .await
        .unwrap();
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.source, w.claude_pct), (Source::Unread, None));
    assert!(w.share().is_nan(), "{w:?}");
    assert_eq!(w.seven_day, None);
    assert!(guard(&db, 2.5, "fix").await.held());
    db.drop().await;
}

#[tokio::test]
async fn real_usage_readings_older_than_7_days_are_pruned_and_newer_ones_kept() {
    let db = TestDb::migrated().await;
    let days = b42_store::usage::READING_KEEP_DAYS as i64;
    assert_eq!(days, 7);
    let now = db_now(&db).await;
    let at = |d: i64, extra: i64| now - d * 86_400 + extra;
    let r = |at| reading(at, Some((10.0, now + 3600)), None);
    // Inserted directly: record_reading would prune the old ones itself.
    for t in [at(days, -60), at(days + 3, 0), at(days, 60), at(1, 0)] {
        sqlx::query(
            "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
             values (to_timestamp($1::float8), 10, now() + interval '1 hour')",
        )
        .bind(t as f64)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let n = b42_store::usage::prune_readings(&db.pool).await.unwrap();
    assert_eq!(n, 2);
    let (left,): (i64,) = sqlx::query_as("select count(*) from plan_usage_readings")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(left, 2);

    // Recording prunes too.
    sqlx::query("update plan_usage_readings set at = now() - interval '8 days' where at < now() - interval '2 days'")
        .execute(&db.pool).await.unwrap();
    record_reading(&db.pool, None, &r(now)).await.unwrap();
    let (left,): (i64,) = sqlx::query_as("select count(*) from plan_usage_readings")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(left, 2); // the 1-day-old one and the new one
    db.drop().await;
}

/// A run in flight of `step`, started `minutes_ago`.
async fn in_flight(db: &TestDb, step: &str, hash: &str, minutes_ago: i32) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, started_at) \
         select id, $1, $2, 'running', now() - make_interval(mins => $3) from bugs",
    )
    .bind(step)
    .bind(hash)
    .bind(minutes_ago)
    .execute(&db.pool)
    .await
    .unwrap();
}

async fn guard(db: &TestDb, window_pu: f64, step: &str) -> Guard {
    let mut tx = db.pool.begin().await.unwrap();
    b42_store::usage::guard(&mut tx, window_pu, step)
        .await
        .unwrap()
}

async fn with_a_bug() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    db
}

#[tokio::test]
async fn sys38_runs_in_flight_and_the_new_one_count_at_their_expected_usage() {
    let db = with_a_bug().await;
    // 64 % used. Runs of `fix` used 0.1, 0.1, 0.1 and 0.9 pu: the 0.75 quantile is 0.3.
    for (hash, pu) in [("a", 0.1), ("b", 0.1), ("c", 0.1), ("d", 0.9)] {
        run(&db, hash, Some(pu), 1.0).await;
    }
    read(&db, 64.0).await;
    // Nothing in flight: the window alone decides.
    let g = guard(&db, 1.875, "fix").await;
    assert_eq!(g.reserved, 0.0);
    assert!(!g.held(), "{g:?}");
    // One `fix` in flight and one more: 0.6 pu, too much.
    in_flight(&db, "fix", "e", 1).await;
    let g = guard(&db, 1.875, "fix").await;
    assert!((g.reserved - 0.6 / 1.875).abs() < 1e-9, "{g:?}");
    assert!(g.held());
    // A step with no history counts the fallback.
    let g = guard(&db, 4.0, "shape").await;
    assert!(
        (g.reserved - (0.3 + FALLBACK_RUN_PU) / 4.0).abs() < 1e-9,
        "{g:?}"
    );
    assert!(!g.held());
    db.drop().await;
}

/// #204: the readings rose from 4 % to 35 % while the runs used 10.85 pu, so the window holds
/// 35 pu. A `test` (p75 1.0 pu) beside a `build` in flight (p75 1.2 pu) fits under 85 %.
#[tokio::test]
async fn issue204_a_test_run_starts_at_35_percent_of_a_window_measured_as_35_pu() {
    let db = with_a_bug().await;
    let now = db_now(&db).await;
    for (age_min, pct) in [(70, 4.0), (0, 35.0)] {
        let r = reading(now - age_min * 60, Some((pct, now + 3600)), None);
        record_reading(&db.pool, None, &r).await.unwrap();
    }
    let history = [("build", 1.2, 4), ("test", 1.0, 5), ("fix", 1.05, 1)];
    for (step, pu, runs) in history {
        for i in 0..runs {
            sqlx::query(
                "insert into step_runs \
                     (bug_id, step, input_hash, status, plan_usage, started_at, ended_at) \
                 select id, $1, $2, 'succeeded', $3, now() - interval '60 minutes', \
                        now() - interval '10 minutes' from bugs",
            )
            .bind(step)
            .bind(format!("{step}{i}"))
            .bind(pu)
            .execute(&db.pool)
            .await
            .unwrap();
        }
    }
    in_flight(&db, "build", "running", 1).await;

    // The window size the daemon runs with.
    let window_pu = b42_store::usage::window_pu_from_env().unwrap();
    let g = guard(&db, window_pu, "test").await;
    assert!(!g.held(), "{g:?}");
    db.drop().await;
}

#[tokio::test]
async fn sys38_a_run_that_stayed_running_too_long_holds_nothing() {
    let db = with_a_bug().await;
    in_flight(&db, "fix", "a", IN_FLIGHT_MINUTES + 1).await;
    assert_eq!(guard(&db, 0.25, "fix").await.reserved, 0.0);
    db.drop().await;
}

#[tokio::test]
async fn sys38_tasks_at_the_same_time_cannot_take_the_same_room() {
    let db = with_a_bug().await;
    // Room for three runs of the fallback 0.25 pu under 85 % of 1.0.
    read(&db, 0.0).await;
    let tries = (0..8).map(|i| {
        let pool = db.pool.clone();
        tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let g = b42_store::usage::guard(&mut tx, 1.0, "fix").await.unwrap();
            if g.held() {
                return false;
            }
            sqlx::query(
                "insert into step_runs (bug_id, step, input_hash, status) \
                 select id, 'fix', $1, 'running' from bugs",
            )
            .bind(format!("t{i}"))
            .execute(&mut *tx)
            .await
            .unwrap();
            tx.commit().await.unwrap();
            true
        })
    });
    let mut taken = 0;
    for t in tries.collect::<Vec<_>>() {
        taken += usize::from(t.await.unwrap());
    }
    assert_eq!(taken, 3);
    db.drop().await;
}

#[tokio::test]
async fn sys38_a_headless_run_that_ended_after_the_reading_is_not_added_to_it() {
    let db = with_a_bug().await;
    record_reading(
        &db.pool,
        None,
        &reading(now_plus(-60), Some((60.0, now_plus(3600))), None),
    )
    .await
    .unwrap();
    for (hash, session) in [("headless", None), ("interactive", Some("s"))] {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, plan_usage, session_id, \
             ended_at) select id, 'fix', $1, 'succeeded', 0.5, $2, now() from bugs",
        )
        .bind(hash)
        .bind(session)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    // Both runs would be 20 % of the window; the share stays the one read.
    let g = guard(&db, 2.5, "fix").await;
    assert!((g.window.share() - 0.6).abs() < 1e-9, "{g:?}");
    assert!(!g.held(), "{g:?}");
    db.drop().await;
}

#[tokio::test]
async fn sys38_a_failed_read_is_tried_again_after_a_minute() {
    let db = TestDb::migrated().await;
    let mut conn = db.pool.acquire().await.unwrap();
    assert!(read_due(&mut conn).await.unwrap());
    record_read_failure(&mut conn, "no claude").await.unwrap();
    assert!(!read_due(&mut conn).await.unwrap());
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!(w.unread.as_deref(), Some("no claude"));

    db.exec("update plan_usage_readings set at = at - interval '61 seconds'")
        .await
        .unwrap();
    assert!(read_due(&mut conn).await.unwrap());
    // A reading clears the reason.
    read(&db, 10.0).await;
    assert!(!read_due(&mut conn).await.unwrap());
    let w = b42_store::usage::plan_window(&db.pool, 2.5).await.unwrap();
    assert_eq!((w.unread, w.claude_pct), (None, Some(10.0)));
    drop(conn);
    db.drop().await;
}

/// A run of the Codex CLI: `running`, or finished with a usage and a cost that would show in
/// any sum that counted it.
async fn codex(db: &TestDb, step: &str, hash: &str, status: &str) {
    sqlx::query(
        "insert into step_runs \
             (bug_id, step, input_hash, status, agent, plan_usage, cost_usd, ended_at) \
         select id, $1, $2, $3, 'codex', \
                case when $3 = 'running' then null else 5.0 end, \
                case when $3 = 'running' then null else 3.0 end, \
                case when $3 = 'running' then null else now() end \
         from bugs",
    )
    .bind(step)
    .bind(hash)
    .bind(status)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn run_cli_a_running_codex_row_changes_nothing_the_guard_reserves() {
    let db = with_a_bug().await;
    read(&db, 64.0).await;
    codex(&db, "fix", "x1", "running").await;
    codex(&db, "shape", "x2", "running").await;
    // Only Codex runs in flight: for Claude nothing is in flight.
    let g = guard(&db, 1.0, "fix").await;
    assert_eq!(g.reserved, 0.0, "{g:?}");
    assert!(!g.held(), "{g:?}");
    // Beside a Claude run in flight, only that one and the new one count.
    in_flight(&db, "fix", "c", 1).await;
    let g = guard(&db, 4.0, "fix").await;
    assert!(
        (g.reserved - 2.0 * FALLBACK_RUN_PU / 4.0).abs() < 1e-9,
        "{g:?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn run_cli_a_finished_codex_row_changes_nothing_expected_of_a_claude_step() {
    let db = with_a_bug().await;
    // Claude's runs of `fix`: the 0.75 quantile is 0.3 pu.
    for (hash, pu) in [("a", 0.1), ("b", 0.1), ("c", 0.1), ("d", 0.9)] {
        run(&db, hash, Some(pu), 1.0).await;
    }
    // More newer Codex runs than the history a step's expected usage comes from.
    for i in 0..=b42_store::usage::EXPECT_RUNS {
        codex(&db, "fix", &format!("x{i}"), "succeeded").await;
    }
    // `shape` has only Codex runs, so Claude has no history of it.
    codex(&db, "shape", "s", "succeeded").await;
    read(&db, 10.0).await;
    in_flight(&db, "fix", "e", 1).await;
    let g = guard(&db, 4.0, "fix").await;
    assert!((g.reserved - 0.6 / 4.0).abs() < 1e-9, "{g:?}");
    let g = guard(&db, 4.0, "shape").await;
    assert!(
        (g.reserved - (0.3 + FALLBACK_RUN_PU) / 4.0).abs() < 1e-9,
        "{g:?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn run_cli_used_pu_counts_claude_rows_only() {
    let db = with_a_bug().await;
    run(&db, "a", Some(0.9), 1.0).await;
    codex(&db, "fix", "x1", "succeeded").await;
    codex(&db, "fix", "x2", "failed").await;
    let w = b42_store::usage::plan_window(&db.pool, 2.0).await.unwrap();
    assert!((w.used_pu - 0.9).abs() < 1e-9, "{w:?}");
    db.drop().await;
}

#[tokio::test]
async fn run_cli_a_hit_usage_limit_holds_for_claude_rows_only() {
    let db = with_a_bug().await;
    read(&db, 10.0).await;
    let hit = |hash: &'static str, agent: &'static str, reset: Option<&'static str>| {
        let pool = db.pool.clone();
        async move {
            sqlx::query(
                "insert into step_runs (bug_id, step, input_hash, status, exit_reason, agent, \
                     ended_at, limit_reset_at) \
                 select id, 'fix', $1, 'failed', 'usage-limit', $2, now(), \
                        now() + $3::interval from bugs",
            )
            .bind(hash)
            .bind(agent)
            .bind(reset)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    // With a reset time named and with none: neither holds Claude.
    hit("x1", "codex", Some("1 hour")).await;
    hit("x2", "codex", None).await;
    assert_eq!(b42_store::usage::limit_hold(&db.pool).await.unwrap(), None);
    let g = guard(&db, 2.0, "fix").await;
    assert_eq!(g.window.usage_limit, None);
    assert!(!g.held(), "{g:?}");
    // A Claude run that hit its limit still holds.
    hit("c", "claude", Some("1 hour")).await;
    assert!(guard(&db, 2.0, "fix").await.held());
    assert!(
        b42_store::usage::limit_hold(&db.pool)
            .await
            .unwrap()
            .is_some()
    );
    db.drop().await;
}

/// The last migration that exists before the one that records a run's CLI.
const BEFORE_RUN_CLI: i64 = 49;

#[tokio::test]
async fn run_cli_a_row_from_before_the_migration_counts_as_claudes() {
    let db = TestDb::empty().await;
    let before: Vec<_> = b42_store::MIGRATOR
        .iter()
        .filter(|m| m.version <= BEFORE_RUN_CLI)
        .cloned()
        .collect();
    let old = sqlx::migrate::Migrator {
        migrations: before.into(),
        ..sqlx::migrate!("./migrations")
    };
    old.run(&db.pool).await.unwrap();
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    run(&db, "a", Some(0.9), 1.0).await;
    in_flight(&db, "fix", "b", 1).await;

    b42_store::migrate(&db.pool).await.unwrap();

    let rows: Vec<(String, bool)> =
        sqlx::query_as("select agent, cost_usd is null from step_runs order by id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [("claude".to_owned(), true), ("claude".to_owned(), true)]
    );
    read(&db, 10.0).await;
    let g = guard(&db, 4.0, "fix").await;
    assert!((g.window.used_pu - 0.9).abs() < 1e-9, "{g:?}");
    // The run in flight and the new one, each expected at the finished run's 0.9 pu.
    assert!((g.reserved - 1.8 / 4.0).abs() < 1e-9, "{g:?}");
    db.drop().await;
}
