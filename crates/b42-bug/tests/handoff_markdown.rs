//! Bug #357: a step's handoff that fails the `markdown` check of CI must not be taken as it
//! is, as no later step may fix it. The step is told (`Err`), or the text is fixed.

use b42_bug::fakes::commit;
use b42_bug::handoff::read;
use std::path::Path;

const PATH: &str = "docs/bugs/357/handoffs/fix.md";

/// The handoff of a run that committed `text`.
fn taken(text: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    read(
        Path::new("/nonexistent"),
        &[commit("m", &[(PATH, &lines)])],
        PATH,
    )
}

fn handoff(state: &str, owner_answers: &str) -> String {
    format!(
        "# Handoff\n\n## State\n\n{state}\n\n## Assumptions\n\nnone\n\n\
         ## Owner answers\n{owner_answers}\n\n## Next\n\nnone\n"
    )
}

#[test]
fn bug357_a_heading_followed_by_text_is_not_taken_as_it_is() {
    // MD022, as in `inbox-cli-resolve.md`.
    let res = taken(&handoff("Done.", "none"));
    assert!(
        res.as_ref()
            .map_or(true, |t| t.contains("## Owner answers\n\nnone")),
        "{res:?}"
    );
}

#[test]
fn bug357_a_space_inside_a_code_span_is_not_taken_as_it_is() {
    // MD038, as in `runs-build.md`.
    let res = taken(&handoff("Ran ` cargo test`.", "\nnone"));
    assert!(
        res.as_ref().map_or(true, |t| !t.contains("` cargo test`")),
        "{res:?}"
    );
}
