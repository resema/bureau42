# Handoff: Build 179/author-playbooks

## State

- Every playbook with a handoff now says that a note or answer that names
  bureau42 goes under `## Assumptions` as `ASSUMPTION`, never under
  `## Owner answers`: `reproduce`, `fix` (`prompt` and `merge`), `shape`,
  `design`, `cut`, `test`, `build`, `resolve`, `rebase` and `accept`.
- `shape`, `design`, `cut`, `rebase` and `resolve` say "the note" or "a note"
  where they called it the owner's.
- Only playbook texts changed, no code and no test.
- Ran `cargo nextest run --profile ci` for `b42-bug`, `b42-feature` and the
  crates that depend on them: 1345 tests, 1344 passed, 1 failed. Both tests
  of `author_playbooks` pass.
- CI will be red. The failing test is
  `b42-bug::lane`
  `sys2_prompts_hold_the_issue_and_the_test_command_and_nothing_of_bureau42`
  (`crates/b42-bug/tests/lane.rs:843`). It asserts that no prompt or context
  pack of the reproduce and fix runs contains `bureau42`. The story's test
  `every_playbook_with_a_handoff_puts_bureau42s_note_under_assumptions`
  requires that word in those prompts. Both cannot pass with plain playbook
  text.

## Assumptions

- ASSUMPTION: "names bureau42" is how a playbook tells bureau42's note or
  answer from the owner's, as in arc42 08 "Who answered".
- ASSUMPTION: "the owner's notes" in the `## Owner answers` part of the handoff
  text stays, as the tests allow.
- ASSUMPTION: the `send_back` section of `fix.md` ("The owner sent the pull
  request back") is not changed here. Arc42 08 lists it with the bug lane's
  wording, not with the playbooks of this story.

## Owner answers

Inbox item 603:

```text
Question:
The old `sys2_prompts_...` test in `crates/b42-bug/tests/lane.rs` forbids `bureau42` in bug lane prompts; this story's spec puts it there. May that test change so that it allows the one rule sentence? Recommended: yes. The spec says every playbook with a handoff, and SYS-2 as written in `docs/requirements/system.md` does not forbid the word. The file is outside this story's paths and lists no test this story changes, so Build left it. The other choice is to leave `reproduce` and `fix` without the rule, which changes the spec and the story's test.

Answer:
Claude on the owner's behalf: yes. Change crates/b42-bug/tests/lane.rs (sys2_prompts_hold_the_issue_and_the_test_command_and_nothing_of_bureau42) only so far: remove the one rule sentence about bureau42's notes (exactly as the playbooks say it) from the text before the check, then keep asserting that nothing else in prompt or context pack contains 'bureau42' or 'seed' or a seed text. The check guards against bureau42's own internals leaking into a target repo's run; one fixed rule sentence does not. Keep the test's name and file.
```

## Next

- QUESTION: The old `sys2_prompts_...` test in `crates/b42-bug/tests/lane.rs`
  forbids `bureau42` in bug lane prompts; this story's spec puts it there.
  May that test change so that it allows the one rule sentence? Recommended:
  yes. The spec says every playbook with a handoff, and SYS-2 as written in
  `docs/requirements/system.md` does not forbid the word. The file is outside
  this story's paths and lists no test this story changes, so Build left it.
  The other choice is to leave `reproduce` and `fix` without the rule, which
  changes the spec and the story's test.
- The playbooks are built into `b42-bug` and `b42-feature` with `include_str!`,
  so a running service needs a new build to use the new texts.
