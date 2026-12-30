//! Who answered (F179, arc42 08 "Who answered"): what the playbooks tell a step
//! about a note or answer that is bureau42's.

use b42_bug::playbook;

const SHAPE: &str = include_str!("../../../playbooks/shape.md");
const DESIGN: &str = include_str!("../../../playbooks/design.md");
const CUT: &str = include_str!("../../../playbooks/cut.md");
const REBASE: &str = include_str!("../../../playbooks/rebase.md");
const RESOLVE: &str = include_str!("../../../playbooks/resolve.md");
const REPRODUCE: &str = include_str!("../../../playbooks/reproduce.md");
const FIX: &str = include_str!("../../../playbooks/fix.md");
const TEST: &str = include_str!("../../../playbooks/test.md");
const BUILD: &str = include_str!("../../../playbooks/build.md");
const ACCEPT: &str = include_str!("../../../playbooks/accept.md");

#[test]
fn f179_shape_design_cut_rebase_and_resolve_say_the_note_not_the_owners() {
    for (name, text) in [
        ("shape", SHAPE),
        ("design", DESIGN),
        ("cut", CUT),
        ("rebase", REBASE),
        ("resolve", RESOLVE),
    ] {
        let text = text.to_lowercase();
        // `the owner's notes` of `## Owner answers` stays: those are the owner's.
        for (at, found) in text.match_indices("owner's note") {
            assert!(
                text[at + found.len()..].starts_with('s'),
                "{name} still says \"owner's note\""
            );
        }
        assert!(!text.contains("owner left a note"), "{name}");
        assert!(text.contains("the note"), "{name}");
    }
}

#[test]
fn f179_every_playbook_with_a_handoff_puts_bureau42s_note_under_assumptions() {
    let mut missing = Vec::new();
    for (name, text, section) in [
        ("reproduce", REPRODUCE, "prompt"),
        ("fix", FIX, "prompt"),
        ("fix", FIX, "merge"),
        ("shape", SHAPE, "prompt"),
        ("design", DESIGN, "prompt"),
        ("cut", CUT, "prompt"),
        ("test", TEST, "prompt"),
        ("build", BUILD, "prompt"),
        ("resolve", RESOLVE, "prompt"),
        ("rebase", REBASE, "prompt"),
        ("accept", ACCEPT, "prompt"),
    ] {
        let section_text = playbook::section(text, section).unwrap();
        assert!(section_text.contains("{handoff}"), "{name} {section}");
        let says = section_text.split("\n\n").any(|p| {
            [
                "bureau42",
                "`## Assumptions`",
                "`ASSUMPTION`",
                "never under `## Owner answers`",
            ]
            .iter()
            .all(|want| p.contains(want))
        });
        if !says {
            missing.push(format!("{name} ({section})"));
        }
    }
    assert!(missing.is_empty(), "not said in: {}", missing.join(", "));
}
