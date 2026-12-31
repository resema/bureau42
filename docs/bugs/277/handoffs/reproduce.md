# Reproduce handoff, bug #277

## State

- Added one test, `crates/b42-bug/tests/bug277.rs`. It seeds `bug/7` with a
  commit made by hand, runs Reproduce on the fakes and requires that `bug/7`
  is not force-pushed.
- It fails now: the lane pushes `("bug/7", "sha1", true)`.
- Full run: 1278 tests, 1277 passed, 1 failed (the new one), 3 skipped.
- Cause: `crates/b42-bug/src/lane.rs:472-477` calls `push_branch` with
  `force = true` without looking at the branch first. The adapter then runs
  `git push --force` (`crates/b42-wire/src/github.rs:96-98`).
- The bug is not fixed. Nothing else changed.

## Assumptions

- ASSUMPTION: the lane learns of foreign commits through the existing port
  `CodeHost::branch_commits`. The fake holds the hand-made commit there. A fix
  that uses a new port method would not see the seeded commit unless the fake
  answers that method from `branch_commits` too.
- ASSUMPTION: a commit with the subject "Correct the total by hand" counts as
  one the lane did not make.
- ASSUMPTION: asking in the Inbox, pushing without force on top, and pushing
  elsewhere all satisfy the issue. The test accepts each of them.
- ASSUMPTION: the lane may still force-push over its own earlier attempt.

## Owner answers

none

## Next

- The test covers foreign commits only. The open pull request case has no
  test: the fakes and `CodeHost` have no way to say that a pull request is
  open for a branch.
- The real `branch_commits` asks GitHub to compare the branch with the default
  branch. For a branch that does not exist this presumably fails, so the fix
  needs to treat that case as "nothing there". The fake returns an empty list.
- The real `branch_commits` returns only messages and a merge flag, no author.
  A hand-made commit whose subject looks like the lane's would pass as its own.
- QUESTION: when `bug/<n>` holds commits the lane did not make, or has an open
  pull request, should the lane ask in the Inbox or take over the pull request?
