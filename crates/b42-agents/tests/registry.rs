//! Story `registry` of feature #230: one list of adapters, found by name. No test here pins
//! the exact list of names: later stories add to it.

use b42_agents::{AgentTable, Registry};
use b42_runner::Step;

fn registry(text: &str) -> Result<Registry, String> {
    let table = AgentTable::parse(text).map_err(|e| format!("{e:#}"))?;
    Registry::from_table(table).map_err(|e| format!("{e:#}"))
}

#[test]
fn an_adapter_that_no_step_is_routed_to_is_found_by_name() {
    let claude_only = registry("").unwrap();
    for step in Step::ALL {
        assert_ne!(claude_only.route(step.as_str()).agent.id().0, "codex");
    }

    for name in ["claude", "codex"] {
        let agent = Registry::adapter(name).unwrap_or_else(|| panic!("no adapter {name}"));
        assert_eq!(agent.id().0, name);
    }
    assert!(Registry::adapter("gemini").is_none());
}

#[test]
fn the_routing_table_and_the_unknown_name_error_take_their_names_from_the_list() {
    let names = Registry::names();
    assert!(names.contains(&"claude"), "{names:?}");
    assert!(names.contains(&"codex"), "{names:?}");

    let error = registry("[agent]\ndefault = \"gemini\"\n")
        .err()
        .expect("an unknown name is an error");
    assert!(error.contains("gemini"), "{error}");

    for name in names {
        let agent = Registry::adapter(name).unwrap_or_else(|| panic!("no adapter {name}"));
        assert_eq!(agent.id().0, name);
        let routed = registry(&format!("[agent.steps.fix]\nagent = \"{name}\"\n")).unwrap();
        assert_eq!(routed.route("fix").agent.id().0, name);
        assert!(error.contains(name), "{name} not in: {error}");
    }
}
