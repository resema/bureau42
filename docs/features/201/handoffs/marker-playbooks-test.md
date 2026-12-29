# Handoff: Test 201/marker-playbooks

## State

- Added one test in `crates/b42-bug/tests/question_playbooks.rs`:
  `every_playbook_with_a_handoff_but_shape_tells_the_question_marker`.
- It fails now because the handoff instructions of `accept.md`, `build.md`,
  `cut.md`, `design.md`, `fix.md`, `rebase.md`, `reproduce.md`, `resolve.md`
  and `test.md` do not name the marker.
- Its check that `shape.md` has no `QUESTION:` already holds, so it shares the
  one test with the failing check.
- Only this test was run, not the whole workspace.
- No stubs were added.

## Assumptions

- ASSUMPTION: the "handoff instruction" is the blank-line separated paragraph
  of the `prompt` section that holds `{handoff}`. In `rebase.md` and
  `resolve.md` that is the whole numbered list.
- ASSUMPTION: the marker is written in backticks, `` `QUESTION:` ``, and the
  same paragraph names `` `## Next` ``.
- ASSUMPTION: the rest of the sentence ("list item", "other notes are not
  asked") is free wording; the test does not check it.
- ASSUMPTION: Shape's whole playbook file never holds `QUESTION:`.
- ASSUMPTION: the feature's acceptance demo scenarios need the daemon and are
  left to other stories and the Accept step.

## Owner answers

none

## Next

- Add the instruction to the handoff paragraph of the nine playbooks, on the
  lines that hold `{handoff}`. Leave `shape.md` unchanged.
- `playbooks/README.md` is in the story paths; no test reads it.
- A new `{...}` placeholder in a playbook would break rendering, so add none.
- The test reads every `playbooks/*.md` with `{handoff}` in its `prompt`
  section, so a later playbook with a handoff must tell the marker too.
