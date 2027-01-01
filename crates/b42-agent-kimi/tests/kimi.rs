//! The Kimi adapter: argv golden (no secret on it), decoder over the recorded fixture,
//! capabilities. The fixture IS a recording (see `tests/fixtures/README.md`).

use b42_agent::{AgentCli, AgentEvent, RunMode, StepRequest, Usage};
use b42_agent_kimi::{DEFAULT_EFFORT, DEFAULT_MODEL, KEY_ENV, KimiAgent};

const PROMPT: &str = "Fix the bug.\nSecond line with \"quotes\" and $VAR.";

fn req(model: &str) -> StepRequest {
    StepRequest {
        prompt: PROMPT.into(),
        model: model.into(),
        effort: String::new(),
        session: None,
    }
}

#[test]
fn argv_golden() {
    let l = KimiAgent.launch(&req("k3"), RunMode::Headless).unwrap();
    let expect: Vec<String> = [
        "kimi",
        "-p",
        "--file",
        "/home/agent/.kimi-code/prompt.md",
        "--output-format",
        "stream-json",
        "-m",
        "k3",
    ]
    .map(String::from)
    .into();
    assert_eq!(l.command, expect);
    assert!(l.dirs.is_empty());
    // The home config and the prompt file.
    let files: Vec<_> = l.files.iter().map(|f| f.rel.as_os_str()).collect();
    assert_eq!(files, [".kimi-code/config.toml", ".kimi-code/prompt.md"]);
    // The prompt is the file's content, verbatim: a dash-leading prompt cannot be misparsed
    // as a flag through --file.
    let prompt = &l.files[1];
    assert_eq!(prompt.content, PROMPT);
}

#[test]
fn empty_model_leaves_the_flag_out() {
    let l = KimiAgent.launch(&req(""), RunMode::Headless).unwrap();
    assert!(!l.command.iter().any(|a| a == "-m"));
}

#[test]
fn no_secret_on_the_argv() {
    let c = KimiAgent.credential();
    assert_eq!(c.env, KEY_ENV);
    let l = KimiAgent.launch(&req("k3"), RunMode::Headless).unwrap();
    // The key's name and Keychain item are not arguments either: it travels in the env only.
    let argv = l.command.join(" ");
    assert!(!argv.contains(c.env) && !argv.contains(c.keychain_item));
    assert!(!argv.contains("sk-"));
}

#[test]
fn capabilities_are_honest() {
    let c = KimiAgent.capabilities();
    assert!(!c.interactive && !c.permission_prompts && !c.chooses_session_id);
    let caps = format!("{c:?}");
    assert!(caps.contains("usage_readings: false"), "{caps}");
    assert!(caps.contains("billed_per_token: true"), "{caps}");
    assert!(KimiAgent.usage_query().is_none());
    assert!(KimiAgent.launch(&req("k3"), RunMode::Interactive).is_err());
    assert_eq!(KimiAgent.plan_reading_file(), None);
}

#[test]
fn decoder_reads_the_session_from_the_recorded_stream() {
    let mut d = KimiAgent.decoder();
    let events: Vec<AgentEvent> = include_str!("fixtures/print-stream.jsonl")
        .lines()
        .flat_map(|l| d.feed(l))
        .collect();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0], AgentEvent::TurnEnded);
    let first = format!("{:?}", events.first());
    assert!(!first.starts_with("Some(Session("), "{first}");
    let AgentEvent::Session(id) = &events[1] else {
        panic!("no session: {events:?}");
    };
    assert_eq!(id, "session_441e75e6-0c3f-46c4-a74d-c63d7f0f63b1");
}

#[test]
fn the_recorded_stream_adds_up_to_zero_usage() {
    // No line of a real run carries token usage: the CLI keeps it in its internal session
    // wire log only.
    let mut d = KimiAgent.decoder();
    let total: Usage = include_str!("fixtures/print-stream.jsonl")
        .lines()
        .flat_map(|l| d.feed(l))
        .filter_map(|e| match e {
            AgentEvent::Usage(u) => Some(u),
            _ => None,
        })
        .fold(Usage::default(), |mut sum, u| {
            sum.add(&u);
            sum
        });
    assert_eq!(total, Usage::default());
}

#[test]
fn kimi_declares_its_own_model_and_effort_as_its_defaults() {
    assert_eq!(KimiAgent.defaults(), (DEFAULT_MODEL, DEFAULT_EFFORT));
    assert_eq!(KimiAgent.defaults(), ("", ""));
}

#[test]
fn kimi_declares_its_api_host() {
    let hosts = KimiAgent.api_hosts();
    assert!(hosts.contains(&"api.moonshot.ai"), "{hosts:?}");
    assert!(!hosts.contains(&"api.openai.com"), "{hosts:?}");
}

#[test]
fn kimi_declares_no_empty_login_form() {
    // An empty form would be found in every file a push scan reads.
    let forms = KimiAgent.login_forms("dummy-login-value");
    assert!(forms.iter().all(|f| !f.is_empty()), "{forms:?}");
}

#[test]
fn render_shows_messages_and_tool_calls() {
    let lines: Vec<String> = include_str!("fixtures/print-stream.jsonl")
        .lines()
        .flat_map(|l| KimiAgent.render_line(l))
        .collect();
    assert_eq!(
        lines,
        vec![
            "> Write {\"path\":\"hello.txt\",\"content\":\"hello\"}",
            "done"
        ]
    );
}

/// The value of the dotted `key` in the headless run's home config.
fn config_setting(key: &str) -> Option<String> {
    let launch = KimiAgent
        .launch(
            &StepRequest {
                prompt: "do the thing".into(),
                model: String::new(),
                effort: String::new(),
                session: None,
            },
            RunMode::Headless,
        )
        .unwrap();
    let config = launch
        .files
        .iter()
        .find(|f| f.rel.as_os_str() == ".kimi-code/config.toml")
        .expect("the run gets a Kimi config (.kimi-code/config.toml)");
    let mut table = String::new();
    for line in config.content.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            table = format!("{}.", name.trim_end_matches(']'));
        } else if let Some((k, v)) = line.split_once('=')
            && format!("{table}{}", k.trim()) == key
        {
            return Some(v.trim().to_owned());
        }
    }
    None
}

#[test]
fn the_home_config_reads_the_key_from_the_env_and_names_the_default_model() {
    assert_eq!(
        config_setting("providers.moonshot.api_key_env").as_deref(),
        Some("\"KIMI_API_KEY\"")
    );
    assert_eq!(
        config_setting("providers.moonshot.base_url").as_deref(),
        Some("\"https://api.moonshot.ai/v1\"")
    );
    assert_eq!(
        config_setting("default_model").as_deref(),
        Some("\"kimi-k3\"")
    );
    // The persistent telemetry switch: the runner cannot pass KIMI_DISABLE_TELEMETRY.
    assert_eq!(config_setting("telemetry").as_deref(), Some("false"));
    // The key itself is never in a file.
    assert!(!config_setting("providers.moonshot.api_key").is_some());
}

fn plan_launch(model: &str) -> b42_agent::Launch {
    KimiAgent::plan(2, 5)
        .launch(&req(model), RunMode::Headless)
        .unwrap()
}

fn plan_config(launch: &b42_agent::Launch) -> &str {
    &launch
        .files
        .iter()
        .find(|f| f.rel.as_os_str() == ".kimi-code/config.toml")
        .expect("the plan run gets a Kimi config (.kimi-code/config.toml)")
        .content
}

#[test]
fn plan_runs_the_membership_config_with_the_plain_argv() {
    let l = plan_launch("");
    // The plan route differs from the API route only in the home config; the argv is the same
    // verified `kimi -p` command (no wrapper: the credential is the environment only).
    assert_eq!(
        l.command,
        [
            "kimi",
            "-p",
            "--file",
            "/home/agent/.kimi-code/prompt.md",
            "--output-format",
            "stream-json",
        ]
        .map(String::from)
        .to_vec(),
        "{:?}",
        l.command
    );
    // No secret and no credential variable's name on the argv.
    let argv = l.command.join(" ");
    assert!(!argv.contains("B42_KIMI_LOGIN"), "{argv}");
    let files: Vec<_> = l.files.iter().map(|f| f.rel.as_os_str()).collect();
    assert_eq!(
        files,
        [".kimi-code/config.toml", ".kimi-code/prompt.md"]
            .map(std::ffi::OsStr::new)
            .to_vec()
    );
}

#[test]
fn the_plan_config_declares_the_managed_provider_without_a_key() {
    let launch = plan_launch("");
    let config = plan_config(&launch);
    assert!(
        config.contains("base_url = \"https://api.kimi.ai/coding/v1\""),
        "{config}"
    );
    assert!(
        config.contains("api_key_env = \"B42_KIMI_LOGIN\""),
        "{config}"
    );
    assert!(
        config.contains("default_model = \"kimi-code/kimi-for-coding\""),
        "{config}"
    );
    // The credential is the run's environment only: no key in the config, and no OAuth file
    // storage (the CLI derives the credential file's name from the machine and would not find
    // a copied one in a container — verified on a real run, 2027-01-01).
    assert!(!config.contains("api_key ="), "{config}");
    assert!(!config.contains("oauth"), "{config}");
}

#[test]
fn plan_capabilities_credential_and_hosts_describe_the_membership() {
    let p = KimiAgent::plan(2, 5);
    let c = p.capabilities();
    assert!(!c.billed_per_token, "{c:?}"); // a run asks the plan window, not the money budget
    assert!(!c.interactive && !c.permission_prompts);
    assert_eq!(p.run_window(), Some((2, 5)));
    assert!(KimiAgent.run_window().is_none());
    assert!(KimiAgent.capabilities().billed_per_token);

    let cred = p.credential();
    assert_eq!(cred.env, "B42_KIMI_LOGIN");
    assert_eq!(cred.label, "Kimi membership login");
    // The API key's env and Keychain item stay the API route's.
    assert_eq!(KimiAgent.credential().env, KEY_ENV);

    let hosts = p.api_hosts();
    assert!(hosts.contains(&"api.kimi.ai"), "{hosts:?}");
    assert!(hosts.contains(&"auth.kimi.ai"), "{hosts:?}");
    assert!(!hosts.contains(&"api.moonshot.ai"), "{hosts:?}");

    // The login is the bare access token: no further form, on the plan route or the API one.
    let forms = p.login_forms("dummy-login-value");
    assert!(forms.is_empty(), "{forms:?}");
    assert!(KimiAgent.login_forms("dummy-login-value").is_empty());
}

#[test]
fn plan_refuses_interactive_runs() {
    assert!(
        KimiAgent::plan(2, 5)
            .launch(&req(""), RunMode::Interactive)
            .is_err()
    );
}
