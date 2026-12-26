use b42_agent_claude::launch::claude_command;
use b42_runner::{ContainerSpec, DockerCli, Secret, Step, StepSpec};
use std::path::PathBuf;

fn spec(token: &str) -> ContainerSpec {
    ContainerSpec {
        name: "b42-run-7".into(),
        image: "b42-agent:dev".into(),
        work_dir: PathBuf::from("/runs/7/work"),
        context_dir: PathBuf::from("/runs/7/context"),
        home_dir: PathBuf::from("/runs/7/home"),
        command: claude_command("do it", "claude-sonnet-5-5", "medium"),
        token: Secret::new(token),
        token_env: "CLAUDE_CODE_OAUTH_TOKEN".into(),
        user: "501:20".into(),
        session_id: None,
    }
}

#[test]
fn sys2_docker_args_mount_work_rw_context_ro_and_never_hold_the_token() {
    let s = spec("sk-ant-oat01-SECRETVALUE");
    let args = DockerCli::run_args(&s);
    let line = args.join(" ");
    assert!(line.contains("--name b42-run-7"));
    assert!(line.contains("-v /runs/7/work:/work "));
    assert!(line.contains("-v /runs/7/context:/context:ro"));
    assert!(line.contains("-w /work"));
    assert!(
        args.windows(2)
            .any(|w| w == ["-e", "CLAUDE_CODE_OAUTH_TOKEN"])
    );
    assert!(!line.contains("SECRETVALUE"));
    assert!(!format!("{s:?}").contains("SECRETVALUE"));
    assert!(line.contains("--output-format stream-json --verbose"));
}

#[test]
fn sys9_input_hash_is_stable_and_changes_with_each_input() {
    let mut a = StepSpec::new(Step::Fix, 1, "prompt");
    a.pack.insert("a.md".into(), "A".into());
    a.pack.insert("b.md".into(), "B".into());
    let h = a.input_hash("sha1");
    assert_eq!(h, a.clone().input_hash("sha1"));
    assert_eq!(h.len(), 64);

    let mut variants = vec![a.input_hash("sha2")];
    let mut m = a.clone();
    m.model = "claude-opus-5".into();
    variants.push(m.input_hash("sha1"));
    let mut m = a.clone();
    m.effort = "high".into();
    variants.push(m.input_hash("sha1"));
    let mut m = a.clone();
    m.prompt = "other".into();
    variants.push(m.input_hash("sha1"));
    let mut m = a.clone();
    m.pack.insert("a.md".into(), "A2".into());
    variants.push(m.input_hash("sha1"));
    let mut m = a.clone();
    m.pack.insert("c.md".into(), "C".into());
    variants.push(m.input_hash("sha1"));
    // Budget and timeout are not inputs.
    let mut m = a.clone();
    m.budget_tokens = 1;
    assert_eq!(h, m.input_hash("sha1"));
    for v in &variants {
        assert_ne!(*v, h);
    }
    let mut all = variants.clone();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), variants.len());
}

#[test]
fn sys44_the_container_config_trusts_work_and_context() {
    let v: serde_json::Value =
        serde_json::from_str(&b42_agent_claude::launch::claude_config_json()).unwrap();
    assert_eq!(v["hasCompletedOnboarding"], true);
    for dir in ["/work", "/context"] {
        assert_eq!(v["projects"][dir]["hasTrustDialogAccepted"], true, "{dir}");
    }
}

#[test]
fn sys44_every_footer_tells_the_agent_to_use_only_allowed_tools() {
    for step in [Step::Shape, Step::Check] {
        let p = StepSpec::new(step, 1, "do it").full_prompt();
        assert!(p.contains("Read and Glob tools, never a shell loop"), "{p}");
        assert!(p.contains("never python, sed or a heredoc"), "{p}");
        assert!(p.contains("one simple command per Bash call"), "{p}");
        assert!(p.contains("no `;`, `&&`, pipes or loops"), "{p}");
    }
}

#[test]
fn an_image_named_b42_is_never_pulled() {
    let mut s = spec("t");
    assert!(DockerCli::run_args(&s).contains(&"--pull=never".to_owned()));
    s.image = "alpine".into();
    assert!(!DockerCli::run_args(&s).contains(&"--pull=never".to_owned()));
}
