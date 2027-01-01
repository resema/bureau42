//! Bug #189: without `B42_CONFIG`, the `[agent]` table is read from
//! `~/.config/bureau42/config.toml`, the settings' file. In a test program of its own with one
//! test: it changes the process environment.

use b42_agents::Registry;

#[test]
fn bug189_the_agent_table_is_read_from_the_default_config_file() {
    let home = std::env::temp_dir().join(format!("b42-agents-home-{}", std::process::id()));
    let dir = home.join(".config/bureau42");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("config.toml"),
        "usage_limit_percent = 85\n\n[agent.steps.test]\nagent = \"codex\"\n",
    )
    .unwrap();
    // SAFETY: the only test of this program, and no other thread reads the environment.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::remove_var("B42_CONFIG");
    }

    let registry = Registry::from_env().unwrap();
    assert_eq!(registry.route("test").agent.id().0, "codex");
    for step in ["reproduce", "fix", "build", "accept"] {
        assert_eq!(registry.route(step).agent.id().0, "claude", "{step}");
    }

    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn login_is_per_agent_and_invalid_settings_fail_closed() {
    use b42_agents::{AgentTable, Registry};
    let registry = |login: &str| {
        Registry::from_table(AgentTable::parse(&format!(
            "[agent.steps.test]\nagent='codex'\n[agent.login.codex]\n{login}"
        ))?)
    };
    for name in ["unknown", "claude"] {
        let table = AgentTable::parse(&format!(
            "[agent.login.{name}]\nauth='plan'\nruns=1\nhours=1"
        ))
        .unwrap();
        assert!(Registry::from_table(table).is_err());
    }
    let r = registry("auth='plan'\nruns=2\nhours=5").unwrap();
    let a = r.route("test").agent;
    assert_eq!(a.run_window(), Some((2, 5)));
    assert!(!a.capabilities().billed_per_token);
    assert_eq!(r.route("fix").agent.run_window(), None);
    assert!(
        registry("auth='api_key'")
            .unwrap()
            .route("test")
            .agent
            .capabilities()
            .billed_per_token
    );
    for invalid in [
        "auth='plan'",
        "auth='plan'\nruns=0\nhours=1",
        "auth='unknown'",
    ] {
        assert!(registry(invalid).is_err());
    }
}

#[test]
fn kimi_plan_login_selects_the_plan_adapter() {
    use b42_agents::{AgentTable, Registry};
    let r = Registry::from_table(
        AgentTable::parse(
            "[agent.steps.test]\nagent='kimi'\n[agent.login.kimi]\nauth='plan'\nruns=2\nhours=5",
        )
        .unwrap(),
    )
    .unwrap();
    let a = r.route("test").agent;
    assert_eq!(a.id().0, "kimi");
    assert_eq!(a.run_window(), Some((2, 5)));
    assert!(!a.capabilities().billed_per_token);
    assert_eq!(a.credential().label, "Kimi membership login");
    // The API-key route stays billed per token.
    let r = Registry::from_table(
        AgentTable::parse("[agent.steps.test]\nagent='kimi'\n[agent.login.kimi]\nauth='api_key'")
            .unwrap(),
    )
    .unwrap();
    let a = r.route("test").agent;
    assert!(a.capabilities().billed_per_token);
    assert_eq!(a.run_window(), None);
}
