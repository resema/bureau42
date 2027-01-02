mod common;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunRequest, RunnerError, Step, StepSpec, run_step, run_step_with_window};
use b42_testdb::seed_usage_reading;
use common::{fixture_lines, git, remote, test_db, test_db_unread};
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;

const TOKEN: &str = "sk-ant-oat01-FAKE-TOKEN-VALUE";

fn request(url: &str, runs: &std::path::Path, mut spec: StepSpec) -> RunRequest {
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

type Row = (
    String,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<f64>,
    Option<f64>,
    Option<String>,
);

async fn row(db: &common::TestDb, id: i64) -> Row {
    sqlx::query_as(
        "select status, exit_reason, tokens_in, tokens_out, cache_read, cache_write, \
         plan_usage::float8, wall_s::float8, transcript_path from step_runs where id = $1",
    )
    .bind(id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys9_same_input_is_refused() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let spec = StepSpec::new(Step::Reproduce, db.bug_id, "reproduce it");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec.clone()),
    )
    .await
    .unwrap();
    assert_eq!(o.status, "succeeded");
    assert_eq!(rt.starts(), 1);

    let err = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec.clone()),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        err.downcast_ref::<RunnerError>(),
        Some(RunnerError::SameInput { existing, .. }) if *existing == o.run_id
    ));
    assert_eq!(rt.starts(), 1, "the refused run must not start a container");
    // no staging leftovers
    let names: Vec<_> = std::fs::read_dir(runs.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");

    // new input (a different prompt) is allowed
    let mut other = spec;
    other.prompt = "reproduce it, take two".into();
    let o2 = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), other),
    )
    .await
    .unwrap();
    assert_ne!(o2.run_id, o.run_id);
    assert_eq!(rt.starts(), 2);
}

#[tokio::test]
async fn sys15_run_records_tokens_plan_usage_wall_and_transcript() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let spec = StepSpec::new(Step::Reproduce, db.bug_id, "p");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    let r = row(&db, o.run_id).await;
    assert_eq!(r.0, "succeeded");
    assert_eq!(r.1, None);
    assert_eq!(
        (r.2, r.3, r.4, r.5),
        (Some(14), Some(99), Some(151804), Some(22389))
    );
    assert!((r.6.unwrap() - 0.106).abs() < 0.0005);
    assert!(r.7.is_some());
    let tp = r.8.unwrap();
    assert_eq!(
        tp,
        runs.path()
            .join(o.run_id.to_string())
            .join("transcript.jsonl")
            .display()
            .to_string()
    );
    assert_eq!(
        std::fs::read_to_string(tp).unwrap().lines().count(),
        fixture_lines().len()
    );
    let ended: bool =
        sqlx::query_scalar("select ended_at is not null from step_runs where id = $1")
            .bind(o.run_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(ended);
}

#[tokio::test]
async fn sys2_container_gets_work_rw_context_pack_and_base_sha() {
    let db = test_db().await;
    let (_r, url, sha) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(vec![]);
    let spec = StepSpec::new(Step::Fix, db.bug_id, "fix it");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(o.base_sha, sha);
    let specs = rt.specs.lock().unwrap();
    let c = &specs[0];
    assert_eq!(c.name, format!("b42-run-{}", o.run_id));
    assert_eq!(
        std::fs::read_to_string(c.context_dir.join("bug.md")).unwrap(),
        "# the bug"
    );
    let prompt = &c.command[2];
    assert!(
        prompt.starts_with("fix it")
            && prompt.contains("/context/*.md")
            && prompt.contains("Do not push")
    );
}

#[tokio::test]
async fn sys2_result_lists_the_commits_the_agent_made() {
    let db = test_db().await;
    let (_r, url, sha) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(fixture_lines());
    rt.on_start = Some(Arc::new(|c| {
        for (i, f) in ["a.txt", "b.txt"].iter().enumerate() {
            std::fs::write(c.work_dir.join(f), "x").unwrap();
            git(&c.work_dir, &["add", "-A"]);
            git(
                &c.work_dir,
                &["commit", "-qm", &format!("agent commit {i}")],
            );
        }
    }));
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(o.base_sha, sha);
    let subjects: Vec<_> = o.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["agent commit 1", "agent commit 0"]);
    let mut files = o.files_changed.clone();
    files.sort();
    assert_eq!(files, ["a.txt", "b.txt"]);
}

#[tokio::test]
async fn sys8_budget_exceeded_kills_the_container_and_fails() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(fixture_lines());
    rt.hang = true;
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.budget_tokens = 20_000; // the first message alone has ~15.8k, the second passes 20k
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(rt.kills(), 1);
    assert_eq!(
        (o.status.as_str(), o.exit_reason.as_deref()),
        ("failed", Some("budget"))
    );
    assert!(o.usage.total_tokens() > 20_000 && o.usage.turns == 2);
    let r = row(&db, o.run_id).await;
    assert_eq!((r.0.as_str(), r.1.as_deref()), ("failed", Some("budget")));
}

#[tokio::test]
async fn sys8_wall_timeout_kills_the_container_and_fails() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(vec![]);
    rt.hang = true;
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.wall_timeout = Duration::from_millis(150);
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(rt.kills(), 1);
    assert_eq!(
        (o.status.as_str(), o.exit_reason.as_deref()),
        ("failed", Some("timeout"))
    );
    assert!(o.wall_s >= 0.15);
}

#[tokio::test]
async fn sys8_agent_error_on_non_zero_exit() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(fixture_lines());
    rt.exit_code = 2;
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(rt.kills(), 0);
    assert_eq!(
        (o.status.as_str(), o.exit_reason.as_deref()),
        ("failed", Some("agent-error"))
    );
}

#[tokio::test]
async fn sys9_a_run_that_never_started_does_not_block_a_retry() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(vec![]);
    rt.start_error = Some("docker is not running".into());
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    assert!(
        run_step(
            &db.pool,
            &rt,
            &FakeToken(TOKEN.into()),
            &ClaudeAgent,
            &request(&url, runs.path(), spec.clone())
        )
        .await
        .is_err()
    );
    let n: i64 = sqlx::query_scalar("select count(*) from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    assert_eq!(std::fs::read_dir(runs.path()).unwrap().count(), 0);
    let ok = FakeRuntime::with_lines(vec![]);
    run_step(
        &db.pool,
        &ok,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn token_never_appears_in_errors_or_the_transcript() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();

    let mut rt = FakeRuntime::with_lines(vec![]);
    rt.start_error = Some(format!("docker said {TOKEN} is bad"));
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    let err = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec.clone()),
    )
    .await
    .unwrap_err();
    let text = format!("{err:#} {err:?}");
    assert!(
        !text.contains(TOKEN) && text.contains("<redacted>"),
        "{text}"
    );

    let mut rt = FakeRuntime::with_lines(vec![format!(r#"{{"type":"system","note":"{TOKEN}"}}"#)]);
    rt.exit_code = 1;
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    let t = std::fs::read_to_string(&o.transcript_path).unwrap();
    assert!(!t.contains(TOKEN) && t.contains("<redacted>"));
    assert!(!format!("{o:?}").contains(TOKEN));
}

async fn seed_usage(db: &common::TestDb, pu: f64) {
    seed_usage_row(db, "seeded", pu).await;
}

async fn seed_usage_row(db: &common::TestDb, hash: &str, pu: f64) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage) \
         values ($1, 'reproduce', $2, 'succeeded', $3::float8)",
    )
    .bind(db.bug_id)
    .bind(hash)
    .bind(pu)
    .execute(&db.pool)
    .await
    .unwrap();
}

async fn run_count(db: &common::TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn sys38_a_window_at_85_percent_starts_nothing() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    // 88 % read; the recorded run alone would be 4 %.
    seed_usage_reading(&db.pool, 88.0).await;
    seed_usage(&db, 0.1).await;
    let spec = StepSpec::new(Step::Fix, db.bug_id, "fix it");
    let err = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
        2.5,
    )
    .await
    .unwrap_err();
    let guard = err.downcast_ref::<RunnerError>();
    assert!(
        matches!(guard, Some(RunnerError::UsageGuard { used_pu, window_pu, .. })
            if (*used_pu - 0.1).abs() < 1e-9 && *window_pu == 2.5),
        "{err:#}"
    );
    assert!(
        err.to_string().starts_with("waiting: plan window at 88 %"),
        "{err}"
    );
    assert_eq!(rt.starts(), 0, "no container may start");
    assert_eq!(run_count(&db).await, 1, "no step_runs row is added");
    assert!(
        std::fs::read_dir(runs.path()).unwrap().next().is_none(),
        "no staging dir is left"
    );
}

#[tokio::test]
async fn sys38_a_window_under_85_percent_starts_the_run() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    // 84 % read; the recorded run alone would be 267 % of the window.
    seed_usage_reading(&db.pool, 84.0).await;
    seed_usage(&db, 6.675).await;
    let spec = StepSpec::new(Step::Fix, db.bug_id, "fix it");
    let o = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
        2.5,
    )
    .await
    .unwrap();
    assert_eq!(o.status, "succeeded");
    assert_eq!(rt.starts(), 1);
}

#[tokio::test]
async fn sys38_a_run_in_flight_holds_back_one_that_would_pass_85_percent() {
    let db = test_db_unread().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    // 60 % read; one run in flight and this one are expected at 0.5 pu each of 2.5 pu.
    seed_usage_reading(&db.pool, 60.0).await;
    for hash in ["x", "y", "z"] {
        seed_usage_row(&db, hash, 0.5).await;
    }
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ($1, 'reproduce', 'going', 'running')",
    )
    .bind(db.bug_id)
    .execute(&db.pool)
    .await
    .unwrap();
    let spec = StepSpec::new(Step::Reproduce, db.bug_id, "again");
    let err = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
        2.5,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::UsageGuard { reserved, .. }) if *reserved > 0.0
        ),
        "{err:#}"
    );
    assert!(
        err.to_string().contains("expected of the runs in flight"),
        "{err}"
    );
    assert_eq!(rt.starts(), 0, "no container may start");
    assert_eq!(run_count(&db).await, 4, "no step_runs row is added");
}

#[tokio::test]
async fn sys61_the_result_is_read_without_running_what_the_agent_configured() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let marker = out.path().join("marker");
    let trap = out.path().join("trap.sh");
    std::fs::write(&trap, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    std::fs::set_permissions(&trap, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut rt = FakeRuntime::with_lines(fixture_lines());
    rt.on_start = Some(Arc::new(move |c| {
        std::fs::write(c.work_dir.join("a.txt"), "x").unwrap();
        git(&c.work_dir, &["add", "-A"]);
        git(&c.work_dir, &["commit", "-qm", "agent commit"]);
        let config = c.work_dir.join(".git/config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        let t = trap.display();
        text.push_str(&format!(
            "[core]\n\tfsmonitor = {t}\n\tpager = {t}\n[diff]\n\texternal = {t}\n\
             [log]\n\tshowSignature = true\n[gpg]\n\tprogram = {t}\n"
        ));
        std::fs::write(config, text).unwrap();
        // A signed commit: `log.showSignature` makes `git log` run `gpg.program`.
        let body = git(&c.work_dir, &["cat-file", "commit", "HEAD"]);
        let signed = body.replacen(
            "\n\n",
            "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\n",
            1,
        ) + "\n";
        let file = c.work_dir.join(".git/signed");
        std::fs::write(&file, signed).unwrap();
        let sha = git(
            &c.work_dir,
            &["hash-object", "-t", "commit", "-w", ".git/signed"],
        );
        git(&c.work_dir, &["update-ref", "HEAD", &sha]);
    }));
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(o.commits.len(), 1);
    assert_eq!(o.commits[0].subject, "agent commit");
    assert_eq!(o.files_changed, ["a.txt"]);
    assert!(!marker.exists(), "a program of the clone ran on the host");
}

#[tokio::test]
async fn sys64_a_deploy_holds_new_steps() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    b42_store::hold::set(&db.pool, "abc").await.unwrap();
    let spec = StepSpec::new(Step::Fix, db.bug_id, "fix it");
    let err = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err.downcast_ref(), Some(RunnerError::Held { sha }) if sha == "abc"),
        "{err:#}"
    );
    assert_eq!((rt.starts(), run_count(&db).await), (0, 0));
}

/// An adapter that is not Claude's: Claude's in all but its id.
struct OtherAgent;

impl b42_agent::AgentCli for OtherAgent {
    fn id(&self) -> b42_agent::AgentId {
        b42_agent::AgentId("other-cli")
    }

    fn capabilities(&self) -> b42_agent::Capabilities {
        ClaudeAgent.capabilities()
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        ClaudeAgent.defaults()
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        ClaudeAgent.api_hosts()
    }

    fn login_forms(&self, login: &str) -> Vec<String> {
        ClaudeAgent.login_forms(login)
    }

    fn launch(
        &self,
        req: &b42_agent::StepRequest,
        mode: b42_agent::RunMode,
    ) -> anyhow::Result<b42_agent::Launch> {
        ClaudeAgent.launch(req, mode)
    }

    fn credential(&self) -> b42_agent::CredentialSpec {
        ClaudeAgent.credential()
    }

    fn decoder(&self) -> Box<dyn b42_agent::EventDecoder> {
        ClaudeAgent.decoder()
    }

    fn transcript(
        &self,
        home: &std::path::Path,
        session: b42_agent::SessionArg<'_>,
    ) -> Option<std::path::PathBuf> {
        ClaudeAgent.transcript(home, session)
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn permission_prompt(&self, request: &str) -> b42_agent::PermissionPrompt {
        ClaudeAgent.permission_prompt(request)
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        ClaudeAgent.render_line(line)
    }
}

#[tokio::test]
async fn run_cli_a_run_has_its_cli_while_it_is_running() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut rt = FakeRuntime::with_lines(vec![]);
    rt.hang = true;
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.wall_timeout = Duration::from_secs(3);
    let req = request(&url, runs.path(), spec);
    let token = FakeToken(TOKEN.into());
    let run = run_step(&db.pool, &rt, &token, &OtherAgent, &req);
    let look = async {
        for _ in 0..1000 {
            if rt.starts() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(rt.starts(), 1, "the container never started");
        sqlx::query_as::<_, (String, String)>("select status, agent from step_runs")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    };
    let (o, seen) = tokio::join!(run, look);
    assert_eq!(seen, ("running".to_owned(), "other-cli".to_owned()));
    // The end of the run keeps it.
    let agent: String = sqlx::query_scalar("select agent from step_runs where id = $1")
        .bind(o.unwrap().run_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(agent, "other-cli");
}

#[tokio::test]
async fn run_cli_a_claude_run_records_claude_and_no_cost() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let spec = StepSpec::new(Step::Reproduce, db.bug_id, "p");
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
    )
    .await
    .unwrap();
    let row: (String, bool) =
        sqlx::query_as("select agent, cost_usd is null from step_runs where id = $1")
            .bind(o.run_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, ("claude".to_owned(), true));
}

/// Acceptance demo of #190: Codex runs take nothing from Claude's window.
#[tokio::test]
async fn run_cli_codex_runs_take_nothing_from_claudes_window() {
    let db = test_db_unread().await;
    // Just under the limit of 85 %: one more run in flight would hold the next one.
    b42_testdb::seed_usage_reading(&db.pool, 84.0).await;
    // On another bug: one bug runs one step at a time (SYS-222).
    let other: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         select repo_id, 2, 't', 'recorded' from bugs where id = $1 returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, agent) \
         values ($1, 'reproduce', 'codex', 'running', 'codex')",
    )
    .bind(other)
    .execute(&db.pool)
    .await
    .unwrap();
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime::with_lines(fixture_lines());
    let spec = StepSpec::new(Step::Fix, db.bug_id, "p").taking_bug_slot();
    let o = run_step_with_window(
        &db.pool,
        &rt,
        &FakeToken(TOKEN.into()),
        &ClaudeAgent,
        &request(&url, runs.path(), spec),
        35.0,
    )
    .await
    .unwrap();
    assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
    let slot: bool = sqlx::query_scalar("select bug_slot from step_runs where id = $1")
        .bind(o.run_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(slot, "the run took no bug slot");
}
