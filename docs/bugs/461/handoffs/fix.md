# Fix #461: conflicting re-apply is asked, not retried

## State

- Fixed for the story lane in `crates/b42-feature/src/story.rs`. When
  `reapply_branch` fails on a conflict, the story goes to `exception` and one
  Inbox item is raised. It names the story, the branch, the commit and the
  conflicting files, with the options `retry` and `drop`. The undo is then
  marked `done`, since the revert is merged, so nothing is tried again.
- `retry` starts the story over from `ready`, with the error text and the note
  as input. The Test step replaces the branch. `drop` drops the story and
  deletes the branch. The item says both.
- This covers both re-apply cases, `protected-path` and `retry`. For an undone
  `retry`, the conflict item takes the place of the old question.
- Any other error from `reapply_branch` is still tried again on the next pass.
- No test file changed and no migration was added.
- `cargo nextest run --profile ci` for `b42-feature`, `b42`, `b42-board`,
  `b42-acceptance`, `b42-wire` and `b42d`: 1295 passed, 0 failed, including
  `bug461_a_conflicting_reapply_is_asked_once_and_not_retried`.
- After that run one function was only rewrapped to the format the check
  asked for. `cargo fmt --all --check`, clippy on `b42-feature` and its 26
  `undo` tests then passed.
- The runs used `CARGO_HOME=/tmp/cargo-home`, as the default is not writable.

## Assumptions

- ASSUMPTION: a conflict is an error from `reapply_branch` whose text starts
  with `Conflict in: <files>`, as `apply_again` in
  `crates/b42-wire/src/daemon.rs` words it for bugs. Other wording is treated
  as a passing failure and retried.
- ASSUMPTION: `retry` and `drop`, the usual story exception, are the right
  options for a conflict. The bug report names none.
- ASSUMPTION: the note "Claude on the owner's behalf: retry. Run 980 was lost
  (no network ~09:10-12:20, daemon restart 11:15), not a failure of the fix."
  is bureau42's, not the owner's. It asks for this step to run again and did
  not change the fix.

## Owner answers

Inbox item 754:

```text
Question:
Should a conflicting re-apply of a design branch in the feature lane be filed as its own bug?

Answer:
Claude on the owner's behalf: yes, its own bug: #474 (feature lane, shape.rs). Keep #461 to the story lane as you built it. The live UndoHost comes with F179's demo story (in the merge queue); its reapply_branch words a conflict as 'Conflict in: <files>' — note that in the PR.
```

## Next

- The live `UndoHost` is not on this branch: only test fakes implement it. Its
  `reapply_branch` has to word a conflict as `Conflict in: <files>`.
- The feature lane (`crates/b42-feature/src/shape.rs`) has the same defect when
  it re-applies a design branch. It is unchanged and has no test for it.
- QUESTION: Should a conflicting re-apply of a design branch in the feature
  lane be filed as its own bug?
