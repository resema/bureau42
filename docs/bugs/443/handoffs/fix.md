# Bug #443: fix

## State

- The owner decided in inbox item 706: ask again. The behaviour the bug
  reports is intended, so `protect::judge` is unchanged.
- Reworded the `approve` line of the item in `protect::ask`
  (`crates/b42-queue/src/protect.rs`): "a later change to these files, on the
  branch or from main, asks again".
- No test file is changed. The test
  `sys62_a_merge_of_main_that_leaves_the_own_protected_diff_keeps_the_approval`
  still fails, with `(merged, asked)` = `(0, 1)`. It expects the rule the
  owner rejected. CI stays red until it is turned around.
- Ran `cargo nextest run` with `--profile ci` for `b42-queue`, `b42`,
  `b42-wire`, `b42d` and `b42-acceptance`: 656 tests, 655 passed, only that
  test failed.
- The runs used `CARGO_HOME=/tmp/cargo-home`, as the default one was not
  writable.

## Assumptions

- ASSUMPTION: SYS-62 in `docs/requirements/system.md` needs no change. It
  already says to ask again when the protected files' content differs from
  what was approved.
- ASSUMPTION: the case to add, a merge of main that changes no protected file
  of the PR, passes with the code as it is. `protect::judge` builds the
  fingerprint from protected files only, but no test of this case was run.

## Owner answers

Inbox item 706:

```text
Question:
Should your approval of a protected path stay valid when a merge of main changes the same file but leaves the pull request's own diff of it unchanged (the test expects yes), or should you be asked again?

Answer:
Owner (relayed by Claude): ask again. When a merge of main changes a protected file of the PR, the owner is asked again, even if the PR's own diff of it is unchanged: the same lines can act differently next to new code. The approval holds only while no protected file of the PR changes its content (what protect::judge does today with the blob fingerprint). So no change to protect::judge. Turn the new test around to pin this rule: a merge of main that changes the same protected file asks again (1 ask, 0 merges), and add the case where the merge of main changes no protected file of the PR, which keeps the approval and merges. Reword the item text in protect::ask to say so: 'a later change to these files, on the branch or from main, asks again'. Bug #443 then ends with these tests and that wording.
```

Inbox item 711:

```text
Question:
TEST CHANGE: crates/b42-queue/tests/protected.rs:176: turn the test around so that a merge of main that changes the same protected file asks again (1 ask, 0 merges), rename it and its doc comment to match, and add the case where the merge of main changes no protected file of the PR, which keeps the approval and merges.

Answer:
yes. Owner's rule (Inbox 706, relayed by Claude): turn the test at crates/b42-queue/tests/protected.rs:176 around (a merge of main that changes the same protected file: 1 ask, 0 merges), rename it and its doc comment, and add the case where the merge of main changes no protected file of the PR (approval kept, merged). This pins the owner's stricter rule; nothing is checked less.
```

## Next

- The test change below is the one inbox item 706 asks for. It is left to the
  step that may change test files.
- QUESTION: TEST CHANGE: crates/b42-queue/tests/protected.rs:176: turn the
  test around so that a merge of main that changes the same protected file
  asks again (1 ask, 0 merges), rename it and its doc comment to match, and
  add the case where the merge of main changes no protected file of the PR,
  which keeps the approval and merges.
