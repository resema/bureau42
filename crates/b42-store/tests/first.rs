//! A chosen bug first (F188, ADR-0043): who may be first, when the choice holds
//! and what the bug waits for (arc42 05 "A chosen bug first").

use b42_store::first::{self, First, Wait};
use b42_store::usage::{self, RawLimit, Reading};
use b42_store::{hold, settings};
use std::time::Duration;

mod common;
use common::TestDb;

const WINDOW_PU: f64 = 2.5;

/// A schema with the repositories `demo` and `other`; `demo` has the recorded
/// bugs #1 and #2, `other` the recorded bug #9.
async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo'), ('other', 'o/other')")
        .await
        .unwrap();
    bug(&db, "demo", 1).await;
    bug(&db, "demo", 2).await;
    bug(&db, "other", 9).await;
    db
}

async fn bug(db: &TestDb, repo: &str, issue: i32) {
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, $2, 't', 'recorded' from repos where name = $1",
    )
    .bind(repo)
    .bind(issue)
    .execute(&db.pool)
    .await
    .unwrap();
}

async fn bug_id(db: &TestDb, repo: &str, issue: i32) -> i64 {
    sqlx::query_scalar(
        "select b.id from bugs b join repos r on r.id = b.repo_id \
         where r.name = $1 and b.issue_number = $2",
    )
    .bind(repo)
    .bind(issue)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// Set the state of the bug with `issue` (issue numbers of `db()` are unique).
async fn state(db: &TestDb, issue: i32, state: &str) {
    sqlx::query("update bugs set state = $1 where issue_number = $2")
        .bind(state)
        .bind(issue)
        .execute(&db.pool)
        .await
        .unwrap();
}

/// A step run of the bug with `issue`.
async fn run(db: &TestDb, issue: i32, step: &str, status: &str, pu: Option<f64>) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage) \
         select id, $2, gen_random_uuid()::text, $3, $4 from bugs where issue_number = $1",
    )
    .bind(issue)
    .bind(step)
    .bind(status)
    .bind(pu)
    .execute(&db.pool)
    .await
    .unwrap();
}

/// Record a reading of `pct` percent, taken `age_minutes` ago.
async fn reading(db: &TestDb, pct: f64, age_minutes: i64) {
    let now: i64 = sqlx::query_scalar("select extract(epoch from now())::bigint")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let r = Reading {
        at: now - age_minutes * 60,
        five_hour: Some(RawLimit {
            pct,
            resets_at: now + 3600,
        }),
        seven_day: None,
    };
    usage::record_reading(&db.pool, None, &r).await.unwrap();
}

async fn read_failure(db: &TestDb, why: &str) {
    let mut conn = db.pool.acquire().await.unwrap();
    usage::record_read_failure(&mut conn, why).await.unwrap();
}

/// A run of bug #9 that hit Claude's usage limit, which resets in an hour.
async fn usage_limit_hit(db: &TestDb) {
    db.exec(
        "insert into step_runs \
             (bug_id, step, input_hash, status, exit_reason, ended_at, limit_reset_at) \
         select id, 'fix', 'limit', 'failed', 'usage-limit', now(), now() + interval '1 hour' \
         from bugs where issue_number = 9",
    )
    .await
    .unwrap();
}

/// The rows of `bug_first` as text, so that any change to them shows.
async fn rows(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar("select row(bug_id, chosen_at)::text from bug_first")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

async fn bugs(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar("select b::text from bugs b order by id")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

async fn choice(db: &TestDb) -> Option<First> {
    first::read(&db.pool).await.unwrap()
}

/// Choosing `issue` is refused and changes neither the choice nor a bug. The
/// choice made before it is bug #2's. Returns why, as the error says it.
async fn refused(db: &TestDb, issue: i32, repo: Option<&str>) -> String {
    let (choice_before, bugs_before) = (rows(db).await, bugs(db).await);
    let e = first::choose(&db.pool, issue, repo)
        .await
        .expect_err("refused");
    assert_eq!(rows(db).await, choice_before, "the choice is unchanged");
    assert_eq!(bugs(db).await, bugs_before, "the bugs are unchanged");
    format!("{e:#}")
}

/// `db()` with bug #2 chosen.
async fn with_choice() -> TestDb {
    let db = db().await;
    first::choose(&db.pool, 2, None).await.unwrap();
    db
}

async fn holds(db: &TestDb) -> bool {
    first::holds(&db.pool).await.unwrap()
}

async fn waits(db: &TestDb) -> Option<Wait> {
    first::waits_for(&db.pool, WINDOW_PU).await.unwrap()
}

#[tokio::test]
async fn f188_a_recorded_bug_is_chosen_by_its_issue_number_and_read_back() {
    let db = db().await;
    assert_eq!(choice(&db).await, None);
    let want = First {
        bug_id: bug_id(&db, "demo", 2).await,
        repo: "demo".into(),
        issue: 2,
    };
    assert_eq!(first::choose(&db.pool, 2, None).await.unwrap(), want);
    assert_eq!(choice(&db).await, Some(want));
    assert_eq!(rows(&db).await.len(), 1);
    db.drop().await;
}

#[tokio::test]
async fn f188_a_reproducing_and_a_red_bug_may_be_chosen() {
    let db = db().await;
    for (issue, s) in [(1, "reproducing"), (2, "red")] {
        state(&db, issue, s).await;
        first::choose(&db.pool, issue, None).await.unwrap();
        assert_eq!(choice(&db).await.unwrap().issue, issue, "{s}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f188_an_issue_with_no_recorded_bug_is_refused() {
    let db = with_choice().await;
    let why = refused(&db, 77, None).await;
    assert!(why.contains("77"), "{why}");
    // Recorded, but not in the repository given.
    let why = refused(&db, 1, Some("other")).await;
    assert!(why.contains('1'), "{why}");
    db.drop().await;
}

#[tokio::test]
async fn f188_a_number_in_two_repositories_needs_the_repository() {
    let db = with_choice().await;
    bug(&db, "other", 1).await;
    let why = refused(&db, 1, None).await;
    assert!(why.contains("demo") && why.contains("other"), "{why}");
    let chosen = first::choose(&db.pool, 1, Some("other")).await.unwrap();
    assert_eq!(chosen.repo, "other");
    assert_eq!(chosen.bug_id, bug_id(&db, "other", 1).await);
    assert_eq!(choice(&db).await, Some(chosen));
    db.drop().await;
}

#[tokio::test]
async fn f188_a_fixing_green_queued_or_done_bug_is_refused_naming_the_state() {
    let db = with_choice().await;
    for s in ["fixing", "green", "queued", "done"] {
        state(&db, 1, s).await;
        let why = refused(&db, 1, None).await;
        assert!(why.contains(s), "{s}: {why}");
    }
    db.drop().await;
}

/// The feature's demo "a finished bug is refused", at the store.
#[tokio::test]
async fn f188_a_finished_bug_is_refused_as_done() {
    let db = db().await;
    state(&db, 1, "done").await;
    let why = refused(&db, 1, None).await;
    assert!(why.contains("#1") && why.contains("done"), "{why}");
    assert_eq!(choice(&db).await, None);
    db.drop().await;
}

#[tokio::test]
async fn f188_a_bug_in_exception_is_refused_also_a_dropped_one() {
    let db = with_choice().await;
    state(&db, 1, "exception").await;
    let why = refused(&db, 1, None).await;
    assert!(why.contains("exception"), "{why}");
    db.exec("update bugs set detail = 'dropped' where issue_number = 1")
        .await
        .unwrap();
    let why = refused(&db, 1, None).await;
    assert!(
        why.contains("exception") || why.contains("dropped"),
        "{why}"
    );
    db.drop().await;
}

#[tokio::test]
async fn f188_a_bug_with_a_running_run_is_refused() {
    let db = with_choice().await;
    for (s, step) in [
        ("recorded", "reproduce"),
        ("reproducing", "reproduce"),
        ("red", "fix"),
    ] {
        db.exec("delete from step_runs").await.unwrap();
        state(&db, 1, s).await;
        run(&db, 1, step, "running", None).await;
        let why = refused(&db, 1, None).await;
        assert!(why.contains("running"), "{s}: {why}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f188_another_bug_replaces_the_choice() {
    let db = with_choice().await;
    first::choose(&db.pool, 9, None).await.unwrap();
    assert_eq!(
        choice(&db).await.unwrap().bug_id,
        bug_id(&db, "other", 9).await
    );
    assert_eq!(rows(&db).await.len(), 1);
    db.drop().await;
}

#[tokio::test]
async fn f188_choosing_the_same_bug_again_changes_nothing() {
    let db = with_choice().await;
    let (before, chosen) = (rows(&db).await, choice(&db).await.unwrap());
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(first::choose(&db.pool, 2, None).await.unwrap(), chosen);
    assert_eq!(rows(&db).await, before, "chosen_at stays");
    db.drop().await;
}

#[tokio::test]
async fn f188_bug_first_holds_at_most_one_row() {
    let db = with_choice().await;
    let second = db
        .exec(
            "insert into bug_first (bug_id, chosen_at) \
             select id, now() from bugs where issue_number = 1",
        )
        .await;
    assert!(second.is_err());
    assert_eq!(rows(&db).await.len(), 1);
    db.drop().await;
}

/// Choosing waits for the lock a deploy hold is set under, and judges the bug
/// only once it has it.
#[tokio::test]
async fn f188_choosing_is_one_transaction_under_the_plan_windows_lock() {
    let db = db().await;
    let mut tx = db.pool.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let pool = db.pool.clone();
    let choosing = tokio::spawn(async move { first::choose(&pool, 2, None).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!choosing.is_finished(), "it waits for the lock");
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'reproduce', 'h', 'running' from bugs where issue_number = 2",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let e = choosing.await.unwrap().expect_err("the run is seen");
    assert!(format!("{e:#}").contains("running"), "{e:#}");
    assert_eq!(rows(&db).await.len(), 0);
    db.drop().await;
}

#[tokio::test]
async fn f188_the_choice_can_be_deleted() {
    let db = with_choice().await;
    first::delete(&db.pool).await.unwrap();
    assert_eq!(choice(&db).await, None);
    assert_eq!(rows(&db).await.len(), 0);
    assert!(!holds(&db).await);
    // With no choice it is no error.
    first::delete(&db.pool).await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f188_deleting_the_bug_removes_the_choice() {
    let db = with_choice().await;
    db.exec("delete from bugs where issue_number = 2")
        .await
        .unwrap();
    assert_eq!(choice(&db).await, None);
    assert_eq!(rows(&db).await.len(), 0);
    db.drop().await;
}

#[tokio::test]
async fn f188_without_a_choice_nothing_holds() {
    let db = db().await;
    assert!(!holds(&db).await);
    db.drop().await;
}

#[tokio::test]
async fn f188_the_choice_holds_while_the_bug_is_recorded_or_red() {
    let db = with_choice().await;
    // Read each time: the same choice, as the bug moves.
    for (s, want) in [
        ("recorded", true),
        ("reproducing", false),
        ("red", true),
        ("fixing", false),
        ("green", false),
        ("queued", false),
        ("done", false),
        ("exception", false),
        ("recorded", true),
    ] {
        state(&db, 2, s).await;
        assert_eq!(holds(&db).await, want, "{s}");
    }
    db.drop().await;
}

#[tokio::test]
async fn f188_the_choice_does_not_hold_while_the_bug_has_a_running_run() {
    let db = with_choice().await;
    run(&db, 2, "reproduce", "running", None).await;
    assert!(!holds(&db).await);
    db.exec("update step_runs set status = 'failed'")
        .await
        .unwrap();
    assert!(holds(&db).await, "an ended run does not count");
    run(&db, 1, "reproduce", "running", None).await;
    assert!(!holds(&db).await, "feature runs start meanwhile");
    assert!(
        first::holds_bugs(&db.pool).await.unwrap(),
        "other bugs stay held"
    );
    db.drop().await;
}

#[tokio::test]
async fn f188_with_a_low_window_and_nothing_else_it_waits_for_nothing() {
    let db = with_choice().await;
    reading(&db, 10.0, 0).await;
    assert_eq!(waits(&db).await, None);
    db.drop().await;
}

#[tokio::test]
async fn f188_a_deploy_hold_is_the_first_wait() {
    let db = with_choice().await;
    hold::set(&db.pool, "abc123").await.unwrap();
    usage_limit_hit(&db).await;
    let wait = waits(&db).await.unwrap();
    assert_eq!(wait, Wait::Deploy);
    assert!(wait.to_string().contains("deploy"), "{wait}");
    db.drop().await;
}

#[tokio::test]
async fn f188_a_hit_usage_limit_is_waited_for_with_its_end() {
    let db = with_choice().await;
    usage_limit_hit(&db).await;
    let until = usage::limit_hold(&db.pool).await.unwrap().unwrap().until;
    let want = Wait::UsageLimit {
        until: until.clone(),
    };
    // Before a missing reading.
    assert_eq!(waits(&db).await, Some(want.clone()));
    // And before a full window.
    reading(&db, 90.0, 0).await;
    assert_eq!(waits(&db).await, Some(want.clone()));
    assert!(want.to_string().contains(&until), "{want}");
    db.drop().await;
}

#[tokio::test]
async fn f188_an_unread_usage_is_not_known_yet_and_names_no_time() {
    let db = with_choice().await;
    let wait = waits(&db).await.unwrap();
    assert_eq!(wait, Wait::UsageUnknown);
    assert_eq!(wait.to_string(), "the plan usage is not known yet");
    // It reads nothing from Claude Code and records nothing.
    let n: i64 = sqlx::query_scalar("select count(*) from plan_usage_readings")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    db.drop().await;
}

/// The guard starts no run on a reading that old, so it is no current reading.
#[tokio::test]
async fn f188_a_reading_too_old_to_start_a_run_is_not_known_yet() {
    let db = with_choice().await;
    reading(&db, 10.0, i64::from(usage::START_READING_MINUTES) + 5).await;
    assert_eq!(waits(&db).await, Some(Wait::UsageUnknown));
    db.drop().await;
}

#[tokio::test]
async fn f188_a_usage_that_cannot_be_read_is_the_wait_with_why() {
    let db = with_choice().await;
    read_failure(&db, "no claude").await;
    let wait = waits(&db).await.unwrap();
    assert_eq!(
        wait,
        Wait::UsageUnreadable {
            why: "no claude".into()
        }
    );
    assert_eq!(wait.to_string(), "the plan usage cannot be read: no claude");
    db.drop().await;
}

#[tokio::test]
async fn f188_a_window_at_the_limit_is_waited_for_with_its_reset_time() {
    let db = with_choice().await;
    reading(&db, 90.0, 0).await;
    let frees_at = usage::plan_window(&db.pool, WINDOW_PU)
        .await
        .unwrap()
        .frees_at
        .unwrap();
    let want = Wait::PlanWindow {
        frees_at: Some(frees_at.clone()),
    };
    assert_eq!(waits(&db).await, Some(want.clone()));
    let text = want.to_string();
    assert!(
        text.contains("plan window") && text.contains(&frees_at),
        "{text}"
    );
    // Before CI.
    state(&db, 2, "reproducing").await;
    assert_eq!(waits(&db).await, Some(want));
    db.drop().await;
}

#[tokio::test]
async fn f188_a_window_full_only_of_runs_in_flight_names_no_reset_time() {
    let db = with_choice().await;
    reading(&db, 64.0, 0).await;
    run(&db, 9, "fix", "running", None).await;
    // 0.25 pu in flight and 0.25 pu more of 1.875 pu, on top of 64 %.
    let wait = first::waits_for(&db.pool, 1.875).await.unwrap().unwrap();
    assert_eq!(wait, Wait::PlanWindow { frees_at: None });
    let text = wait.to_string();
    assert!(text.contains("plan window"), "{text}");
    assert!(!text.chars().any(|c| c.is_ascii_digit()), "{text}");
    db.drop().await;
}

/// Runs of `reproduce` cost much and runs of `fix` little, so the window has
/// room for a fix and none for a reproduce.
#[tokio::test]
async fn f188_the_window_is_judged_for_the_bugs_next_step() {
    let db = with_choice().await;
    run(&db, 9, "reproduce", "succeeded", Some(0.6)).await;
    run(&db, 9, "fix", "succeeded", Some(0.01)).await;
    run(&db, 9, "fix", "running", None).await;
    reading(&db, 64.0, 0).await;
    let full = Some(Wait::PlanWindow { frees_at: None });
    assert_eq!(waits(&db).await, full, "recorded: reproduce");
    state(&db, 2, "red").await;
    assert_eq!(waits(&db).await, None, "red: fix");
    state(&db, 2, "reproducing").await;
    assert_eq!(waits(&db).await, Some(Wait::Ci), "reproducing: fix");
    db.drop().await;
}

#[tokio::test]
async fn f188_a_reproducing_bug_waits_for_ci() {
    let db = with_choice().await;
    state(&db, 2, "reproducing").await;
    reading(&db, 10.0, 0).await;
    let wait = waits(&db).await.unwrap();
    assert_eq!(wait, Wait::Ci);
    assert!(wait.to_string().contains("CI"), "{wait}");
    // Before the running step of another bug of its repository.
    run(&db, 1, "reproduce", "running", None).await;
    assert_eq!(waits(&db).await, Some(Wait::Ci));
    db.drop().await;
}

#[tokio::test]
async fn f188_it_waits_for_the_running_step_of_another_bug_of_its_repository() {
    let db = with_choice().await;
    reading(&db, 10.0, 0).await;
    // A bug of another repository does not count.
    run(&db, 9, "reproduce", "running", None).await;
    assert_eq!(waits(&db).await, None);
    run(&db, 1, "reproduce", "running", None).await;
    assert_eq!(waits(&db).await, Some(Wait::OtherBug));
    db.drop().await;
}

/// Sets the settings file, once per process: nextest gives each test its own.
#[tokio::test]
async fn f188_a_window_that_cannot_be_judged_is_the_wait() {
    let db = with_choice().await;
    reading(&db, 10.0, 0).await;
    let dir = std::env::temp_dir().join(format!("b42-first-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    std::fs::write(&file, "usage_limit_percent = 1000\n").unwrap();
    settings::enable_file(file);

    let wait = waits(&db).await.expect("never nothing on an error");
    let Wait::Unjudged { ref error } = wait else {
        panic!("{wait:?}");
    };
    assert!(
        error.contains("config.toml") && error.contains("1 to 100"),
        "{error}"
    );
    assert!(wait.to_string().contains(error.as_str()), "{wait}");
    // A deploy hold still comes first.
    hold::set(&db.pool, "abc123").await.unwrap();
    assert_eq!(waits(&db).await, Some(Wait::Deploy));

    std::fs::remove_dir_all(&dir).unwrap();
    db.drop().await;
}

#[tokio::test]
async fn f188_an_error_is_never_answered_with_nothing_to_wait_for() {
    let db = with_choice().await;
    reading(&db, 10.0, 0).await;
    db.exec("drop table deploy_hold").await.unwrap();
    let answer = first::waits_for(&db.pool, WINDOW_PU).await;
    assert!(!matches!(answer, Ok(None)), "{answer:?}");
    db.drop().await;
}
