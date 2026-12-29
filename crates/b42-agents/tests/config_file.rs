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
