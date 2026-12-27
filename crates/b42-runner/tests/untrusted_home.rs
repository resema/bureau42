//! SYS-61: the run's home is written by the agent: the host neither reads nor writes through a
//! symlink out of it.

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::permission::{DIR_REL, PermissionWatch};
use b42_runner::rate_limits::RateLimitWatch;
use b42_runner::{RunMode, RunRequest, Step, StepSpec, run_step};
use common::{TestDb, remote, test_db, test_db_unread};
use std::os::unix::fs::symlink;
use std::sync::Arc;
use std::time::Duration;

const LINE: &str = r#"{"type":"assistant","message":{"id":"m1","model":"m","content":[{"type":"text","text":"MARKER"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}}"#;

/// An interactive run whose home holds what `plant(home, outside, session)` puts there.
async fn transcript_of(plant: fn(&std::path::Path, &std::path::Path, &str)) -> String {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let out = outside.path().to_owned();
    let mut rt = FakeRuntime {
        exit_after_script: true,
        ..Default::default()
    };
    rt.on_start = Some(Arc::new(move |c| {
        plant(&c.home_dir, &out, c.session_id.as_deref().unwrap());
    }));
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = RunMode::Interactive;
    spec.idle_grace = Duration::from_millis(200);
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken("sk-ant-oat01-FAKE".into()),
        &ClaudeAgent,
        &req,
    )
    .await
    .unwrap();
    std::fs::read_to_string(o.transcript_path).unwrap()
}

#[tokio::test]
async fn sys61_a_symlinked_session_file_is_not_copied() {
    let t = transcript_of(|home, out, sid| {
        std::fs::write(out.join("s.jsonl"), format!("{LINE}\n")).unwrap();
        let dir = home.join(".claude/projects/-work");
        std::fs::create_dir_all(&dir).unwrap();
        symlink(out.join("s.jsonl"), dir.join(format!("{sid}.jsonl"))).unwrap();
    })
    .await;
    assert!(!t.contains("MARKER"), "{t}");
}

#[tokio::test]
async fn sys61_a_session_file_in_a_symlinked_folder_is_not_copied() {
    let t = transcript_of(|home, out, sid| {
        std::fs::write(out.join(format!("{sid}.jsonl")), format!("{LINE}\n")).unwrap();
        let dir = home.join(".claude/projects");
        std::fs::create_dir_all(&dir).unwrap();
        symlink(out, dir.join("-work")).unwrap();
    })
    .await;
    assert!(!t.contains("MARKER"), "{t}");
}

async fn run_row(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ($1, 'reproduce', 'w', 'running') returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys61_a_symlinked_usage_file_is_no_reading() {
    let db = test_db_unread().await;
    let run = run_row(&db).await;
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let text = format!(
        r#"{{"at":{now},"status":{{"rate_limits":{{"five_hour":{{"used_percentage":42,"resets_at":{}}}}}}}}}"#,
        now + 3600
    );
    std::fs::write(outside.path().join("u.json"), text).unwrap();
    std::fs::create_dir(home.path().join(".b42")).unwrap();
    symlink(
        outside.path().join("u.json"),
        home.path().join(".b42/u.json"),
    )
    .unwrap();
    RateLimitWatch::new(run, home.path(), ".b42/u.json")
        .poll(&db.pool)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from plan_usage_readings")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn sys61_permission_files_are_not_followed_out_of_the_home() {
    let db = test_db().await;
    let run = run_row(&db).await;
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret");
    let request = r#"{"tool_name":"Bash","tool_input":{"command":"MARKER"}}"#;
    std::fs::write(&secret, request).unwrap();
    let dir = home.path().join(DIR_REL);
    std::fs::create_dir_all(&dir).unwrap();
    // A request that is a symlink is no request.
    symlink(&secret, dir.join("1.request.json")).unwrap();
    let agent = ClaudeAgent;
    let mut watch = PermissionWatch::new(&agent, run, home.path());
    watch.poll(&db.pool).await.unwrap();
    let bodies: Vec<String> = sqlx::query_scalar("select title || body from inbox_items")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert!(bodies.is_empty(), "{bodies:?}");
    // A symlink where the answer is written is replaced, not written through.
    std::fs::write(dir.join("2.request.json"), r#"{"tool_name":"Bash"}"#).unwrap();
    symlink(&secret, dir.join("2.answer.tmp")).unwrap();
    watch.poll(&db.pool).await.unwrap();
    sqlx::query("update inbox_items set answer = 'allow', answered_at = now()")
        .execute(&db.pool)
        .await
        .unwrap();
    watch.poll(&db.pool).await.unwrap();
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), request);
    assert_eq!(
        std::fs::read_to_string(dir.join("2.answer")).unwrap(),
        "allow\n"
    );
}

#[tokio::test]
async fn sys61_a_symlinked_permission_folder_is_not_watched() {
    let db = test_db().await;
    let run = run_row(&db).await;
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("1.request.json"),
        r#"{"tool_name":"MARKER"}"#,
    )
    .unwrap();
    let dir = home.path().join(DIR_REL);
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    symlink(outside.path(), &dir).unwrap();
    let agent = ClaudeAgent;
    PermissionWatch::new(&agent, run, home.path())
        .poll(&db.pool)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from inbox_items")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
