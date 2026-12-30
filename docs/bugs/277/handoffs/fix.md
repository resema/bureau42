# Fix handoff, bug #277

## State

- Reproduce now looks at `bug/<n>` before it pushes. If the branch has an open
  pull request, or a commit the lane did not make, it pushes nothing and raises
  an Inbox item with `retry` and `drop`. The item names the pull request and the
  commits.
- It looks twice: before the agent run, and again before the push.
- Its own commits are non-merge commits with the subject `Reproduce #<n>` or
  `Reproduce #<n>: ...`. It still force-pushes over those.
- New port method `CodeHost::open_pr_of`, implemented in
  `crates/b42-wire/src/github.rs`.
- The GitHub `branch_commits` now answers an empty list for a branch that does
  not exist. It used the compare call, where that case is a 404.
- Changed the fake in `crates/b42-bug/src/fakes.rs`: `branch_commits` now gets a
  run's commits when they are pushed, not when the run ends. Without this, five
  tests in `lane.rs` saw commits of rejected runs as commits on the branch.
- No test file changed. The full run passed: 1278 tests, 3 skipped. Clippy and
  fmt are clean.
- No test covers the open pull request case or the two new GitHub calls
  (`open_pr_of` and the 404 handling).

## Assumptions

- ASSUMPTION: asking in the Inbox is the wanted behaviour for now. The issue
  allows it or taking over the pull request; asking changes nothing on GitHub.
- ASSUMPTION: the commit subject is enough to tell the lane's own attempts. A
  hand-made commit with that subject would be overwritten. An agent attempt
  that was pushed with another subject raises an Inbox item on the rerun.
- ASSUMPTION: any open pull request from `bug/<n>` at Reproduce time is not the
  lane's, because the lane opens its own only after the fix.

## Owner answers

none

## Next

- QUESTION: when `bug/<n>` holds someone else's work, is an Inbox item enough,
  or should the lane take over the open pull request?
- QUESTION: the feature lane also force-pushes without this check (`story.rs`
  Test step, `accept.rs`, and `shape.rs` for a new branch). Should that be a
  bug of its own?
- A commit added between the second look and the push would still be lost. A
  `git push --force-with-lease` would close that gap.
- The fixes for #266 and #275 are still only on `fix/266-orchestrator` and
  `fix/275-orchestrator`, as the issue says. This change does not restore them.
