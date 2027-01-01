//! F179, story `author-playbooks`: the playbook texts follow arc42 08 "Who answered". A note may
//! come from bureau42, so no playbook calls it the owner's, and no handoff puts bureau42's note
//! or answer under `## Owner answers`.

use b42_bug::playbook::{FIX, REPRODUCE, section};
use b42_feature::accept::ACCEPT;
use b42_feature::cut::CUT;
use b42_feature::design::DESIGN;
use b42_feature::rebase::REBASE;
use b42_feature::shape::SHAPE;
use b42_feature::story::{BUILD, RESOLVE, TEST};

/// The text of a section, with the line breaks and runs of spaces taken out.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn shape_design_cut_rebase_and_resolve_say_the_note() {
    let playbooks = [
        ("shape", SHAPE),
        ("design", DESIGN),
        ("cut", CUT),
        ("rebase", REBASE),
        ("resolve", RESOLVE),
    ];
    let mut wrong = Vec::new();
    for (name, text) in playbooks {
        for part in ["prompt", "retry"] {
            let body = section(text, part).unwrap_or_else(|_| panic!("{name}: no {part} section"));
            // `the owner's notes` names what goes under `## Owner answers` and stays.
            let said = flat(body).to_lowercase().replace("owner's notes", "");
            for phrase in ["owner's note", "owner left a note"] {
                if said.contains(phrase) {
                    wrong.push(format!("{name}.md, {part}: says \"{phrase}\""));
                }
            }
            if part == "retry" && !said.contains("the note") {
                wrong.push(format!("{name}.md, {part}: does not say \"the note\""));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_playbook_with_a_handoff_puts_bureau42s_note_under_assumptions() {
    let playbooks: [(&str, &str, &[&str]); 10] = [
        ("reproduce", REPRODUCE, &["prompt"]),
        ("fix", FIX, &["prompt", "merge"]),
        ("shape", SHAPE, &["prompt"]),
        ("design", DESIGN, &["prompt"]),
        ("cut", CUT, &["prompt"]),
        ("test", TEST, &["prompt"]),
        ("build", BUILD, &["prompt"]),
        ("resolve", RESOLVE, &["prompt"]),
        ("rebase", REBASE, &["prompt"]),
        ("accept", ACCEPT, &["prompt"]),
    ];
    let rule = [
        "bureau42",
        "note",
        "answer",
        "`## Assumptions`",
        "`ASSUMPTION`",
        "never under `## Owner answers`",
    ];
    let mut wrong = Vec::new();
    for (name, text, parts) in playbooks {
        for part in parts {
            let body = section(text, part).unwrap_or_else(|_| panic!("{name}: no {part} section"));
            assert!(body.contains("{handoff}"), "{name}.md, {part}: no handoff");
            // The rule stands in one paragraph, so that its parts belong together.
            let stated = body
                .split("\n\n")
                .map(flat)
                .any(|paragraph| rule.iter().all(|words| paragraph.contains(words)));
            if !stated {
                wrong.push(format!("{name}.md, {part}: the rule is missing"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
