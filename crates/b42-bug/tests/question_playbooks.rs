//! Every step that writes a handoff, Shape excepted (ADR-0005), is told how to
//! mark a question for the owner: a list item in `## Next` that starts with
//! `QUESTION:`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use b42_bug::playbook::section;

const MARKER: &str = "`QUESTION:`";

/// The playbooks that have a handoff and must tell the marker.
const TOLD: [&str; 9] = [
    "accept.md",
    "build.md",
    "cut.md",
    "design.md",
    "fix.md",
    "rebase.md",
    "reproduce.md",
    "resolve.md",
    "test.md",
];

/// The prompt of every playbook that asks for a handoff, by file name.
fn prompts_with_a_handoff() -> BTreeMap<String, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playbooks");
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("playbooks directory") {
        let path = entry.expect("playbook entry").path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "README.md" || !name.ends_with(".md") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("playbook text");
        let prompt = section(&text, "prompt").expect("prompt section");
        if prompt.contains("{handoff}") {
            found.insert(name, prompt.to_owned());
        }
    }
    found
}

/// The paragraphs of `prompt` that name the handoff file to write.
fn handoff_instruction(prompt: &str) -> String {
    prompt
        .split("\n\n")
        .filter(|p| p.contains("{handoff}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn every_playbook_with_a_handoff_but_shape_tells_the_question_marker() {
    let mut prompts = prompts_with_a_handoff();

    let shape = prompts.remove("shape.md").expect("Shape has a handoff");
    assert!(
        !shape.contains("QUESTION:"),
        "Shape asks no marked question (ADR-0005)"
    );

    for name in TOLD {
        assert!(prompts.contains_key(name), "{name} has no handoff");
    }

    let silent: Vec<&String> = prompts
        .iter()
        .filter(|(_, prompt)| {
            let instruction = handoff_instruction(prompt);
            !(instruction.contains(MARKER) && instruction.contains("`## Next`"))
        })
        .map(|(name, _)| name)
        .collect();
    assert!(
        silent.is_empty(),
        "handoff instruction without {MARKER}: {silent:?}"
    );
}
