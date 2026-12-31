# Handoff: Test 179/author-playbooks

## State

- Added `crates/b42-feature/tests/author_playbooks.rs` with 2 tests:
  - `shape_design_cut_rebase_and_resolve_say_the_note`
  - `every_playbook_with_a_handoff_puts_bureau42s_note_under_assumptions`
- Ran `cargo nextest run -p b42-feature --profile ci` with
  `--test author_playbooks`: both fail on the playbook texts.
- No stubs and no playbook changes.

## Assumptions

- ASSUMPTION: commit b6d6ec1 is not in this clone, so the tests are written
  anew from the spec, arc42 08 "Who answered" and the `author-lanes` Test
  handoff.
- ASSUMPTION: the acceptance demo has no scenario of its own for this story, so
  the tests check the two points of the story's spec.
- ASSUMPTION: every section that names the handoff path states the rule in one
  paragraph, with no blank line inside it (a numbered list counts as one).
- ASSUMPTION: that paragraph holds the words `bureau42`, `note`, `answer`,
  `## Assumptions` and `ASSUMPTION` (both in backticks), and the exact phrase
  "never under" followed by `## Owner answers` in backticks.
- ASSUMPTION: the phrase "owner's notes" may stay. No other "owner's note" and
  no "owner left a note" stays in the prompt or retry section of shape, design,
  cut, rebase or resolve, and each retry section says "the note".

## Owner answers

none

## Next

- The sections that need the rule are the `prompt` section of all ten
  playbooks with a handoff, and also the `merge` section of `fix.md`.
- Arc42 08 words the rule as: a note or answer that names bureau42 is not the
  owner's; it goes under `## Assumptions`, starting with `ASSUMPTION`, never
  under `## Owner answers`. The test wants `ASSUMPTION` in backticks.
