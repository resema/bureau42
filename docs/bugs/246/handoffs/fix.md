# Bug #246: fix handoff

## State

Before any step of a bug, the lane now asks GitHub how its issue is closed
(`IssueForge::closed_as`, checked in `tick` in `crates/b42-bug/src/lane.rs`).

- Closed as completed: the bug goes to `done`.
- Closed as not planned or duplicate: the bug is dropped. It stays in state
  `exception`, with the detail `dropped: <reason>`.
- The reason is in the bug's detail, which `b42 bug show` prints.
- A step that is already running is not interrupted. The next tick stops the
  bug.
- Exempt: the bug's own fix is merged (merge commit recorded, or the queue has
  merged the pull request). CI on the default branch is still judged.

The daemon, `first` and the Accept lane now recognise a dropped bug with a
reason as dropped (`Bug::dropped` and the same condition in SQL).

The merge queue failed on `ci / rust`. The CI log given says no more. After
the merge of `main`, `crates/b42-wire/tests/first_lane.rs` did not compile: its
`IssueForge` has no `closed_as`. The method now has a default that says open.

`cargo fmt` and clippy (`-D warnings`, workspace) are clean. The tests of
`b42-bug` and of every crate that depends on it pass: 956 passed, 0 skipped.
No test file is changed. No test covers the exemption, the duplicate reason, or
the drop marker in `first` and the Accept lane.

## Assumptions

- ASSUMPTION: a dropped bug stays in state `exception`; no new `dropped` state
  and no migration.
- ASSUMPTION: `duplicate` drops the bug, and so does a reason not known here.
  An issue closed without a reason counts as completed.
- ASSUMPTION: after the bug's own merge the lane keeps waiting for CI on the
  default branch, even though the issue is already closed, so that a red run
  is still reported.
- ASSUMPTION: a failure to read the issue fails the tick, so no step runs
  until it can be read.
- ASSUMPTION: an `IssueForge` without its own `closed_as` may treat every issue
  as open. The GitHub adapter and `Fake` both have their own.

## Owner answers

none

## Next

- Each tick of an unfinished bug now makes one more GitHub API call.
- A dropped or done bug stays so when its issue is reopened.
- A drop by closed issue does not withdraw the bug's open Inbox item,
  pull request or queue entry.
- QUESTION: If the issue is closed while the bug has an open pull request or a
  queue entry, should the lane also close or cancel them? Today they are left,
  and a queued pull request can still merge.
- QUESTION: After the bug's own pull request merged, is it right to wait for CI
  on main and report a red run, instead of going to `done` at once?
