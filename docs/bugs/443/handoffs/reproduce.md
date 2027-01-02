# Bug #443: reproduce

## State

- Changed only tests, in `crates/b42-queue/tests/protected.rs`, as inbox items
  706 and 711 ask.
- The test at line 176 is turned around and renamed to
  `sys62_a_merge_of_main_that_changes_a_protected_file_asks_again`. It expects
  `(merged, asked)` = `(0, 1)`, the entry still `queued` and no merge call for
  pull request 1.
- Added `sys62_a_merge_of_main_that_changes_no_protected_file_keeps_the_approval`:
  another pull request moves main, the queue merges main into the approved
  branch (new head), and it merges with `(merged, asked)` = `(1, 0)`.
- Both pass with the code as it is. The reported behaviour is intended, so no
  test reproduces a defect.
- Ran `cargo nextest run --workspace --profile ci` with
  `CARGO_HOME=/tmp/cargo-home`, as the default one was not writable: 2211
  tests passed, 4 skipped. `cargo fmt --all --check` reported nothing.

## Assumptions

- ASSUMPTION: for the case without a protected change, a merge of main that
  changes an unprotected file (`src/a.rs`) is enough. A merge that changes a
  protected file the pull request does not touch is not tested.
- ASSUMPTION: the new head made by the fake forge's `update_branch` stands for
  the merge of main into the branch.

## Owner answers

Inbox item 706:

```text
Question:
Should your approval of a protected path stay valid when a merge of main
changes the same file but leaves the pull request's own diff of it unchanged
(the test expects yes), or should you be asked again?

Answer:
Owner (relayed by Claude): ask again. When a merge of main changes a protected
file of the PR, the owner is asked again, even if the PR's own diff of it is
unchanged: the same lines can act differently next to new code. The approval
holds only while no protected file of the PR changes its content (what
protect::judge does today with the blob fingerprint). So no change to
protect::judge. Turn the new test around to pin this rule: a merge of main that
changes the same protected file asks again (1 ask, 0 merges), and add the case
where the merge of main changes no protected file of the PR, which keeps the
approval and merges. Reword the item text in protect::ask to say so: 'a later
change to these files, on the branch or from main, asks again'. Bug #443 then
ends with these tests and that wording.
```

Inbox item 711:

```text
Question:
TEST CHANGE: crates/b42-queue/tests/protected.rs:176: turn the test around so
that a merge of main that changes the same protected file asks again (1 ask,
0 merges), rename it and its doc comment to match, and add the case where the
merge of main changes no protected file of the PR, which keeps the approval and
merges.

Answer:
yes. Owner's rule (Inbox 706, relayed by Claude): turn the test at
crates/b42-queue/tests/protected.rs:176 around (a merge of main that changes
the same protected file: 1 ask, 0 merges), rename it and its doc comment, and
add the case where the merge of main changes no protected file of the PR
(approval kept, merged). This pins the owner's stricter rule; nothing is
checked less.
```

## Next

- Nothing is left to fix in code. `protect::judge` stays as it is, and the item
  text in `protect::ask` already reads "a later change to these files, on the
  branch or from main, asks again".
- The "Expected" part of the issue is replaced by the owner's answer in inbox
  item 706.
