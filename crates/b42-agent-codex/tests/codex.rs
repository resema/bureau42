//! The Codex adapter: argv golden (no secret on it), decoder over the fixture, capabilities.
//! The fixture is NOT a recording (ASSUMPTION, see `tests/fixtures/README.md`).

use b42_agent::{AgentCli, AgentEvent, RunMode, StepRequest, Usage};
use b42_agent_codex::{CodexAgent, KEY_ENV};

const PROMPT: &str = "Fix the bug.\nSecond line with \"quotes\" and $VAR.";

fn req(model: &str, effort: &str) -> StepRequest {
    StepRequest {
        prompt: PROMPT.into(),
        model: model.into(),
        effort: effort.into(),
        session: None,
    }
}

#[test]
fn argv_golden() {
    let l = CodexAgent
        .launch(&req("gpt-x", "high"), RunMode::Headless)
        .unwrap();
    let expect: Vec<String> = [
        "codex",
        "exec",
        "--json",
        "--model",
        "gpt-x",
        "--effort",
        "high",
        "--dangerously-bypass-approvals-and-sandbox",
        "--skip-git-repo-check",
        "--web-search",
        "disabled",
        "--no-subagents",
        "-C",
        "/work",
        "--",
        PROMPT,
    ]
    .map(String::from)
    .into();
    assert_eq!(l.command, expect);
    assert!(l.dirs.is_empty());
    // #232: the only file is the run's Codex config.
    let files: Vec<_> = l.files.iter().map(|f| f.rel.as_os_str()).collect();
    assert_eq!(files, [".codex/config.toml"]);
}

#[test]
fn empty_model_and_effort_leave_the_flags_out() {
    let l = CodexAgent.launch(&req("", ""), RunMode::Headless).unwrap();
    assert!(!l.command.iter().any(|a| a == "--model" || a == "--effort"));
}

#[test]
fn no_secret_on_the_argv() {
    let c = CodexAgent.credential();
    assert_eq!(c.env, KEY_ENV);
    let l = CodexAgent
        .launch(&req("m", "medium"), RunMode::Headless)
        .unwrap();
    // The key's name and Keychain item are not arguments either: it travels in the env only.
    let argv = l.command.join(" ");
    assert!(!argv.contains(c.env) && !argv.contains(c.keychain_item));
    assert!(!argv.contains("sk-"));
}

#[test]
fn capabilities_are_honest() {
    let c = CodexAgent.capabilities();
    assert!(!c.interactive && !c.permission_prompts && !c.chooses_session_id);
    let caps = format!("{c:?}");
    assert!(caps.contains("usage_readings: false"), "{caps}");
    assert!(caps.contains("billed_per_token: true"), "{caps}");
    assert!(CodexAgent.usage_query().is_none());
    assert!(
        CodexAgent
            .launch(&req("m", "e"), RunMode::Interactive)
            .is_err()
    );
    assert_eq!(CodexAgent.plan_reading_file(), None);
}

#[test]
fn decoder_counts_usage_once_per_turn() {
    let mut d = CodexAgent.decoder();
    let events: Vec<AgentEvent> = include_str!("fixtures/exec-json.jsonl")
        .lines()
        .flat_map(|l| d.feed(l))
        .collect();
    let u = |input, output, cache_read| {
        AgentEvent::Usage(Usage {
            turns: 1,
            input,
            output,
            cache_read,
            ..Usage::default()
        })
    };
    // `thread.started` comes first: the id Codex chose for its session.
    let first = format!("{:?}", events.first());
    assert!(first.starts_with("Some(Session("), "{first}");
    assert!(
        first.contains("0199a213-81c0-7800-8aa1-bbab2a035a53"),
        "{first}"
    );
    assert_eq!(events[1..], [u(315, 122, 24448), u(1000, 50, 0)]);
}

#[test]
fn codex_declares_its_own_model_and_effort_as_its_defaults() {
    assert_eq!(CodexAgent.defaults(), ("", "medium"));
}

#[test]
fn codex_declares_its_api_host() {
    let hosts = CodexAgent.api_hosts();
    assert!(hosts.contains(&"api.openai.com"), "{hosts:?}");
    assert!(!hosts.contains(&"api.anthropic.com"), "{hosts:?}");
}

#[test]
fn codex_declares_no_empty_login_form() {
    // An empty form would be found in every file a push scan reads.
    let forms = CodexAgent.login_forms("dummy-login-value");
    assert!(forms.iter().all(|f| !f.is_empty()), "{forms:?}");
}

#[test]
fn render_shows_messages_and_commands() {
    let lines: Vec<String> = include_str!("fixtures/exec-json.jsonl")
        .lines()
        .flat_map(|l| CodexAgent.render_line(l))
        .collect();
    assert_eq!(
        lines,
        vec![
            "> bash -lc ls",
            "Repo contains docs, sdk, and examples directories.",
            "Second turn."
        ]
    );
}

#[test]
fn only_a_plan_error_can_report_a_subscription_limit() {
    let plan = CodexAgent::plan(3, 5);
    let mut decoder = plan.decoder();
    for line in [
        r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#,
        r#"{"type":"error","code":"usage_limit_reached"}"#,
    ] {
        assert!(matches!(
            &decoder.feed(line)[..],
            [AgentEvent::UsageLimit(None)]
        ));
        assert!(CodexAgent.decoder().feed(line).is_empty());
    }
    assert!(
        decoder
            .feed(r#"{"type":"item.completed","message":"usage limit"}"#)
            .is_empty()
    );
    assert!(
        decoder
            .feed(r#"{"type":"error","message":"login expired"}"#)
            .is_empty()
    );
}
