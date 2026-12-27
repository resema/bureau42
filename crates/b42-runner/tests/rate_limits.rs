//! The plan's real usage from the status line of an interactive run. Fakes only: the script
//! runs with plain `sh` in a temp dir, the guard with the fake runtime.
mod common;
use b42_agent::{AgentCli, RunMode, SessionRef, StepRequest};
use b42_agent_claude::ClaudeAgent;
use b42_agent_claude::launch::{claude_interactive_command, interactive_settings_json};
use b42_agent_claude::rate_limits::{self, SCRIPT};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::rate_limits::RateLimitWatch;
use b42_runner::{RunRequest, RunnerError, Step, StepSpec, run_step_with_window};
use b42_store::usage::{Source, parse_reading_file};
use common::{fixture_lines, remote, test_db_unread};
use std::io::Write;
use std::process::{Command, Stdio};

const WITH: &str = r#"{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":42.5,"resets_at":1766592000},"seven_day":{"used_percentage":11,"resets_at":1767000000}}}"#;
const WITHOUT: &str = r#"{"model":{"id":"x"},"cwd":"/work"}"#;
const ONLY_SEVEN: &str =
    r#"{"rate_limits":{"seven_day":{"used_percentage":80,"resets_at":1767000000}}}"#;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// Run the script with `stdin`; returns its stdout.
fn run_script(dir: &std::path::Path, stdin: &str) -> String {
    let script = dir.join("statusline.sh");
    std::fs::write(&script, SCRIPT).unwrap();
    let mut child = Command::new("sh")
        .arg(&script)
        .env("B42_RL_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn real_usage_the_script_keeps_the_stdin_with_a_time_and_prints_the_share() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_script(dir.path(), WITH);
    assert_eq!(out.trim(), "5h 42.5 %");
    let text = std::fs::read_to_string(dir.path().join("rate_limits.json")).unwrap();
    let r = parse_reading_file(&text).expect("a reading");
    assert!(r.at > 1_700_000_000);
    assert_eq!(r.five_hour.unwrap().pct, 42.5);
    assert_eq!(r.seven_day.unwrap().pct, 11.0);
    // No temp file is left behind.
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.contains(".tmp."))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn real_usage_without_rate_limits_the_file_has_no_reading_and_the_text_is_short() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(run_script(dir.path(), WITHOUT).trim(), "b42");
    let text = std::fs::read_to_string(dir.path().join("rate_limits.json")).unwrap();
    assert_eq!(parse_reading_file(&text), None);
}

#[test]
fn real_usage_with_only_seven_day_the_text_stays_short_and_the_reading_has_one_window() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(run_script(dir.path(), ONLY_SEVEN).trim(), "b42");
    let text = std::fs::read_to_string(dir.path().join("rate_limits.json")).unwrap();
    let r = parse_reading_file(&text).unwrap();
    assert_eq!((r.five_hour, r.seven_day.unwrap().pct), (None, 80.0));
}

#[test]
fn real_usage_the_settings_json_has_the_status_line_next_to_the_hook() {
    let v: serde_json::Value = serde_json::from_str(&interactive_settings_json()).unwrap();
    assert_eq!(v["statusLine"]["type"], "command");
    assert_eq!(
        v["statusLine"]["command"],
        "sh /home/claude/.b42/statusline.sh"
    );
    assert_eq!(
        v["hooks"]["PermissionRequest"][0]["hooks"][0]["type"],
        "command"
    );

    let c = claude_interactive_command("p", "m", "e", "sid");
    let at = c.iter().position(|a| a == "--settings").unwrap();
    assert_eq!(c[at + 1], interactive_settings_json());
}

#[test]
fn real_usage_install_writes_an_executable_script() {
    let home = tempfile::tempdir().unwrap();
    let req = StepRequest {
        prompt: "p".into(),
        model: "m".into(),
        effort: "e".into(),
        session: Some(SessionRef("sid".into())),
    };
    let launch = ClaudeAgent.launch(&req, RunMode::Interactive).unwrap();
    launch.install(home.path()).unwrap();
    let p = home.path().join(rate_limits::SCRIPT_REL);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), SCRIPT);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(p.metadata().unwrap().permissions().mode() & 0o111, 0o111);
}

async fn readings(db: &common::TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from plan_usage_readings")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn real_usage_the_watch_records_a_reading_once_per_change() {
    let db = test_db_unread().await;
    let run_id: i64 = sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status) \n         values ($1, 'reproduce', 'w', 'running') returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut watch = RateLimitWatch::new(run_id, home.path(), ".b42/rate_limits.json");
    watch.poll(&db.pool).await.unwrap(); // no file yet
    assert_eq!(readings(&db).await, 0);

    let dir = home.path().join(".b42");
    std::fs::create_dir_all(&dir).unwrap();
    run_script(&dir, WITHOUT);
    watch.poll(&db.pool).await.unwrap();
    assert_eq!(readings(&db).await, 0, "no rate_limits, no reading");

    let status = format!(
        r#"{{"rate_limits":{{"five_hour":{{"used_percentage":42,"resets_at":{}}}}}}}"#,
        now() + 3600
    );
    run_script(&dir, &status);
    watch.poll(&db.pool).await.unwrap();
    watch.poll(&db.pool).await.unwrap(); // the script rewrote nothing new
    run_script(&dir, &status); // rewritten with the same values and a new time
    watch.poll(&db.pool).await.unwrap();
    assert_eq!(readings(&db).await, 1);

    run_script(&dir, &status.replace(":42,", ":50,"));
    watch.poll(&db.pool).await.unwrap();
    assert_eq!(readings(&db).await, 2);
}

fn request(url: &str, runs: &std::path::Path, bug_id: i64) -> RunRequest {
    let mut spec = StepSpec::new(Step::Reproduce, bug_id, "reproduce it");
    spec.pack.insert("bug.md".into(), "# the bug".into());
    RunRequest {
        spec,
        repo_url: url.into(),
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.into(),
    }
}

async fn seed_reading(db: &common::TestDb, pct: f64, resets_in: i64) {
    sqlx::query(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
         values (now(), $1, now() + make_interval(secs => $2))",
    )
    .bind(pct)
    .bind(resets_in as f64)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn real_usage_a_reading_at_85_percent_holds_the_guard_with_no_run_recorded() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    seed_reading(&db, 86.0, 3600).await;
    let req = request(&url, runs.path(), db.bug_id);
    let err = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
        2.5,
    )
    .await
    .unwrap_err();
    let guard = err.downcast_ref::<RunnerError>();
    assert!(
        matches!(guard, Some(RunnerError::UsageGuard { basis: Source::Claude, share, .. })
            if (*share - 0.86).abs() < 1e-9),
        "{err:#}"
    );
    assert!(
        err.to_string()
            .starts_with("waiting: plan window at 86 % (claude), new runs wait from 85 %"),
        "{err}"
    );
    assert_eq!(rt.starts(), 0);
}

#[tokio::test]
async fn real_usage_a_reading_under_85_percent_lets_a_run_start() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    seed_reading(&db, 84.0, 3600).await;
    let req = request(&url, runs.path(), db.bug_id);
    run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
        2.5,
    )
    .await
    .unwrap();
    assert_eq!(rt.starts(), 1);
}

#[tokio::test]
async fn real_usage_a_reading_past_its_reset_is_not_judged_by_and_no_run_starts_unread() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    // The old reading said 10 %, but its window has reset. The new read has just failed, so
    // nothing is asked here.
    seed_reading(&db, 10.0, -60).await;
    let mut conn = db.pool.acquire().await.unwrap();
    b42_store::usage::record_read_failure(&mut conn, "down for the test")
        .await
        .unwrap();
    drop(conn);
    let req = request(&url, runs.path(), db.bug_id);
    let err = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken("t".into()),
        &ClaudeAgent,
        &req,
        2.5,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::UsageGuard {
                basis: Source::Unread,
                ..
            })
        ),
        "{err:#}"
    );
    assert_eq!(
        err.to_string(),
        "waiting: the plan usage cannot be read (down for the test), no new run starts"
    );
    assert_eq!(rt.starts(), 0);
}
