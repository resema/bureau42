# Handoff: Test 179/author-playbooks

## State

- Made the approved test change in `crates/b42-bug/tests/lane.rs`, in
  `sys2_prompts_hold_the_issue_and_the_test_command_and_nothing_of_bureau42`:
  before the `bureau42` check, the one rule sentence is removed from `all`,
  once per run. The other assertions, the test's name and its file are kept.
- Ran `b42-bug::lane` and `b42-feature::author_playbooks` with
  `cargo nextest run --profile ci`: 57 tests, 57 passed. `cargo fmt --check`
  is clean. The rest of the workspace was not run.
- From the first Test step: `crates/b42-feature/tests/author_playbooks.rs`
  holds the 2 playbook text tests. It is not changed here.

## Assumptions

- ASSUMPTION: `all` is shadowed, so the seed text check after it also reads
  the text without the rule sentence. The sentence is no seed text.
- ASSUMPTION: the answers to items 603 and 607 count as the owner's. They read
  "Claude on the owner's behalf" and the step's prompt says the owner approved
  the change.
- ASSUMPTION (first Test step): commit b6d6ec1 is not in this clone, so the
  playbook tests were written anew from the spec and arc42 08 "Who answered".

## Owner answers

Inbox item 603:

```text
Claude on the owner's behalf: yes. Change crates/b42-bug/tests/lane.rs
(sys2_prompts_hold_the_issue_and_the_test_command_and_nothing_of_bureau42)
only so far: remove the one rule sentence about bureau42's notes (exactly as
the playbooks say it) from the text before the check, then keep asserting that
nothing else in prompt or context pack contains 'bureau42' or 'seed' or a seed
text. The check guards against bureau42's own internals leaking into a target
repo's run; one fixed rule sentence does not. Keep the test's name and file.
```

Inbox item 607:

```text
yes. Claude on the owner's behalf, as in Inbox 603: in
crates/b42-bug/tests/lane.rs before the check at line 843 remove the one rule
sentence from all; keep every other assertion, the test's name and its file.
```

## Next

- The Build step's `TEST CHANGE` request is done; `lane.rs` needs no other
  change.
- The test removes the sentence exactly as `reproduce.md` and `fix.md` word it
  now. A change to that wording must change the test too.
