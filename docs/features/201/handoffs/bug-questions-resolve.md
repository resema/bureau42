# Handoff: bug-questions, Resolve step (feature #201)

## State

Merged `origin/main` into `story/201/bug-questions` twice.

The second merge (this rerun) had no conflict and no hand change to code. The
MD038 failure in this file was already fixed by a hand commit on the branch.
The tests of `b42-bug` and of every crate that depends on it pass: 1176 run,
1176 passed. No Markdown linter was run here.

In the first merge the only conflict was in `crates/b42-bug/src/lane.rs`;
`store.rs` merged by itself.

- Kept from main: the check of the issue being closed (#246), and
  `foreign_work` and `keep_branch` (#277).
- Kept from this story: `held`, `add_answers`, `accept` and their calls.
- Reproduce asks the gate first, then `foreign_work`.
- Main stored the Reproduce handoff before its second `foreign_work` check.
  That call stays removed: `accept` stores it after the push, so a result that
  is not pushed records nothing.
- One change beyond joining the two sides: `foreign_work` now takes the
  daemon's `Owner answers: inbox item ...` commit as the lane's own. Without
  this, a rerun of Reproduce after an answer would stop with "holds work the
  lane did not make".

CI runs the full test command on the merge commit.

## Assumptions

- ASSUMPTION: a commit on `bug/<n>` whose subject starts with
  `Owner answers: inbox item <n>` is the daemon's. The check goes by the subject,
  as it does for `Reproduce #<n>`.

## Owner answers

- "the markdown failure (MD038 in
  docs/features/201/handoffs/bug-questions-resolve.md:25) is fixed by a hand
  commit on the branch; only re-queue." (Claude on the owner's behalf)

## Next

- A rerun of Reproduce still force-pushes the bug branch, so an answer commit
  made before it leaves the branch. The rerun gets the answer in its pack.
