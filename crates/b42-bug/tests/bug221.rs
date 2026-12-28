//! Bug #221: steps build and test the whole workspace, so they hit the time limit. The
//! playbooks must name the per-crate commands.

use b42_bug::playbook::{FIX, REPRODUCE, section};

const BUILD: &str = include_str!("../../../playbooks/build.md");

#[test]
fn bug221_build_fix_and_reproduce_prompts_name_the_per_crate_commands() {
    let missing: Vec<&str> = [("build", BUILD), ("fix", FIX), ("reproduce", REPRODUCE)]
        .into_iter()
        .filter(|(_, playbook)| {
            !section(playbook, "prompt")
                .unwrap()
                .contains("cargo nextest run -p ")
        })
        .map(|(name, _)| name)
        .collect();
    assert!(
        missing.is_empty(),
        "no per-crate test command in the prompt of: {missing:?}"
    );
}
