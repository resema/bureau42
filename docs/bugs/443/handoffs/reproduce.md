# Bug #443: reproduce

## State

- Added one failing test to `crates/b42-queue/tests/protected.rs`:
  `sys62_a_merge_of_main_that_leaves_the_own_protected_diff_keeps_the_approval`.
- The test: the owner approves a change of a protected file, another pull
  request has changed another line of that file on main, and main is merged
  into the branch. It expects a merge and no new question.
- It fails today with `(merged, asked)` = `(0, 1)`, expected `(1, 0)`.
- Cause: `protect::judge` (`crates/b42-queue/src/protect.rs`) builds the
  approval's fingerprint from each protected path and its blob at the head.
  A merge of main that changes the same file gives a new blob, although the
  pull request's own change is the same.
- Ran `cargo nextest run` with `--profile ci` for `b42-queue`, `b42`,
  `b42-wire`, `b42d` and `b42-acceptance`: 656 tests, 655 passed, only the new
  test failed.
- `CARGO_HOME` (`/home/claude/.cargo`) was not writable, so the runs used
  `CARGO_HOME=/tmp/cargo-home`. Nothing in the repository changed for this.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: the owner wants an approval to survive a merge of main that
  leaves the pull request's own diff of the protected paths unchanged. A merge
  of main can change what those lines do in context.
- ASSUMPTION: "unchanged" covers the case where main edits other lines of the
  same protected file. The test uses this case, without shifting line numbers.
- ASSUMPTION: the test covers the owner's approval only. It says nothing on
  bureau42's own approval, which holds for the whole diff (ADR-0035 point 7).

## Owner answers

Inbox item 706:

```text
Question:
Should your approval of a protected path stay valid when a merge of main changes the same file but leaves the pull request's own diff of it unchanged (the test expects yes), or should you be asked again?

Answer:
Owner (relayed by Claude): ask again. When a merge of main changes a protected file of the PR, the owner is asked again, even if the PR's own diff of it is unchanged: the same lines can act differently next to new code. The approval holds only while no protected file of the PR changes its content (what protect::judge does today with the blob fingerprint). So no change to protect::judge. Turn the new test around to pin this rule: a merge of main that changes the same protected file asks again (1 ask, 0 merges), and add the case where the merge of main changes no protected file of the PR, which keeps the approval and merges. Reword the item text in protect::ask to say so: 'a later change to these files, on the branch or from main, asks again'. Bug #443 then ends with these tests and that wording.
```

## Next

- QUESTION: Should your approval of a protected path stay valid when a merge of
  main changes the same file but leaves the pull request's own diff of it
  unchanged (the test expects yes), or should you be asked again?
- For the fix: `ChangedFile` holds only the blob at the head, not a patch. The
  fake forge takes a blob's name as its content, so the diff can be computed
  from `tree` and `blob` of main and head. A fix that reads GitHub's `patch`
  field instead must also teach `crates/b42-queue/src/fake.rs` to give one.
- The item text says "a later change to these files asks again"
  (`protect::ask`). A fix should word it to match the new rule.
