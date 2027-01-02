//! One test process with a private Kimi home. No network or host credentials.
mod common;
use b42_agents::{AgentTable, Registry};
use b42_bug::ports::Step;
use b42_feature::ports::StepGate;
use b42_runner::fake::FakeRuntime;
use b42_runner::runner::{RunRequest, run_step_with_window};
use b42_runner::runtime::{Secret, TokenSource};
use b42_runner::spec::{Step as RunStep, StepSpec};
use b42_wire::gate::RegistryGate;

struct NoApiKey;
impl TokenSource for NoApiKey {
    fn token(&self) -> anyhow::Result<Secret> {
        panic!("unexpected API key lookup")
    }
}

#[tokio::test]
async fn parallel_plan_runs_share_only_the_host_read_and_reserve_the_last_slot_once() {
    let home = tempfile::tempdir().unwrap();
    let source = r#"{"access_token":"access-secret","refresh_token":"host-only","expires_at":123}"#;
    std::fs::create_dir(home.path().join("credentials")).unwrap();
    std::fs::write(
        home.path().join("credentials/kimi-code-env-test.json"),
        source,
    )
    .unwrap();
    std::fs::write(
        home.path().join("config.toml"),
        "[providers.\"managed:kimi-code\"]\n\
         type = \"kimi\"\n\
         base_url = \"https://api.kimi.ai/coding/v1\"\n\
         \n\
         [providers.\"managed:kimi-code\".oauth]\n\
         storage = \"file\"\n\
         key = \"oauth/kimi-code-env-test\"\n\
         oauth_host = \"https://auth.kimi.ai\"\n",
    )
    .unwrap();
    // This integration binary has one test and the runtime is single threaded.
    unsafe { std::env::set_var("KIMI_CODE_HOME", home.path()) };
    let db = common::TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    // A bug for each run: one bug runs one step at a time.
    let mut ids = [0_i64; 3];
    for (issue, id) in (1..).zip(&mut ids) {
        *id = sqlx::query_scalar("insert into bugs(repo_id,issue_number,title,state) values ($1,$2,'t','recorded') returning id")
            .bind(repo).bind(issue).fetch_one(&db.pool).await.unwrap();
    }
    let registry = Registry::from_table(
        AgentTable::parse(
            "[agent]\ndefault='kimi'\n[agent.login.kimi]\nauth='plan'\nruns=2\nhours=5",
        )
        .unwrap(),
    )
    .unwrap();
    let agent = registry.default_agent();
    let gate = RegistryGate::new(db.pool.clone(), registry, 1.0);
    assert!(gate.waits(Step::Reproduce).await.unwrap().is_none());
    let root = common::tmp("plan-kimi");
    let (base, _, _) = common::remote_and_clone(&root);
    let rt = FakeRuntime::with_lines(vec![r#"{"message":"access-secret"}"#.into()]);
    let run = |id: i64, prompt: &str| RunRequest {
        spec: StepSpec::new(RunStep::Reproduce, id, prompt).taking_bug_slot(),
        repo_url: format!("{base}/o/r.git"),
        base_branch: "main".into(),
        merge_branch: None,
        image: "fake".into(),
        runs_dir: root.join("runs"),
    };
    let (a, b, c) = (run(ids[0], "a"), run(ids[1], "b"), run(ids[2], "c"));
    let start = |req| run_step_with_window(&db.pool, &rt, &NoApiKey, agent.as_ref(), req, 1.0);
    let (a, b, c) = tokio::join!(start(&a), start(&b), start(&c));
    let results = [a, b, c];
    assert_eq!(rt.starts(), 2, "{results:?}");
    let slots: i64 = sqlx::query_scalar("select count(*) from step_runs where bug_slot")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(slots, 2, "both recorded runs take a bug slot");
    let wait = gate.waits(Step::Reproduce).await.unwrap().unwrap();
    assert!(wait.contains("kimi plan"), "{wait}");
    for result in results {
        match result {
            Err(e) => assert_eq!(e.to_string(), wait),
            Ok(o) => {
                let transcript = std::fs::read_to_string(
                    root.join(format!("runs/{}/transcript.jsonl", o.run_id)),
                )
                .unwrap();
                assert!(!transcript.contains("secret"));
            }
        }
    }
    for spec in rt.specs.lock().unwrap().iter() {
        // The snapshot is the bare access token; the host-only refresh token never travels.
        assert_eq!(spec.token.expose(), "access-secret");
        // The credential is the environment only: no credential file in the run's home, and
        // the home config names the variable without holding the value.
        assert!(!spec.home_dir.join(".kimi-code/credentials").exists());
        let config = std::fs::read_to_string(spec.home_dir.join(".kimi-code/config.toml")).unwrap();
        assert!(config.contains("api.kimi.ai/coding"), "{config}");
        assert!(config.contains("api_key_env"), "{config}");
        assert!(!config.contains("secret"), "{config}");
    }
    assert_eq!(
        std::fs::read_to_string(home.path().join("credentials/kimi-code-env-test.json")).unwrap(),
        source
    );
    db.drop().await;
}
