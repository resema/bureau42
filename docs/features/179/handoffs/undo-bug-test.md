# Feature 179 undo-bug test handoff

## State

- Added 7 failing tests in `crates/b42-bug/tests/undo.rs`: protected path,
  `send back` and `retry`, each not merged and merged, and "no step starts
  while the undo is open".
- Added 1 failing test in `crates/b42-wire/tests/undo_bug.rs` (demo "review
  and undo"): the daemon's `run_lane` carries the undo of a `done` bug.
- Added compile-only stubs:
  - `crates/b42-bug/src/ports.rs`: the empty trait `Undo`.
  - `crates/b42-bug/src/lane.rs`: `Lane::with_undo`.
  - `crates/b42-bug/src/fakes.rs`: `impl Undo for Fake`, and `Fake::reverts`,
    `Fake::reapplied` and `Fake::branch_head`.
- As committed, the tests stop at `with_undo`. With it returning `self` for
  one local run, all 8 compiled and failed at a missing behaviour or a stub.
  What follows those points has not run against any implementation.

## Assumptions

- ASSUMPTION The five ports cannot revert, put a branch back or apply a
  change again, and `Ports` cannot gain a field without changing existing
  tests. So the lane gets a sixth port, `Undo`, through `with_undo`. Build
  chooses its methods. A lane without it works as today.
- ASSUMPTION `Fake::reverts` lists what the shared `carry` asked to revert.
  The fake revert returns `Revert::Opened` with a number other than 101;
  `carry` writes the queue row itself.
- ASSUMPTION `Fake::reapplied` lists (fresh branch, judged head). The change
  is applied again with git, with no agent step. The fake leaves the new head
  green, for example by taking the next `ci_for_pushes` result as a push does.
- ASSUMPTION Putting a branch back updates `Fake::branch_head`.
- ASSUMPTION Not merged, the same pull request is queued again, so that the
  queue asks. Merged, a new pull request is opened from a fresh branch.
- ASSUMPTION A record of a `retry` has no `head` (`decide.rs` writes none).
  The judged head is then the bug branch as it was when `retry` was read.
- ASSUMPTION An undone `retry` raises the exception again with the same
  subject and title, and the options `retry` and `drop`.
- ASSUMPTION An undone `send back` also clears the bug's `owner_note`.

## Owner answers

Inbox item 641:

```text
Question:
when the undo of a merged bug fix asks again, should bureau42 reopen the bug's issue? The tests accept either.

Answer:
Owner (relayed by Claude): yes, reopen the bug's issue when the undo of a merged bug fix asks again, so the issue is not closed while its fix is reverted; the rewound bug must not stay closed as done.
```

## Next

- `open_bugs` in `daemon.rs` leaves out `done` bugs. It has to include a bug
  with an open undo.
- After a merged fix the issue is closed, and `Fake::closed_as` says so. The
  rewound bug must not be closed as `done` by `close_if_issue_closed`.
- QUESTION: when the undo of a merged bug fix asks again, should bureau42
  reopen the bug's issue? The tests accept either.
- The live port has to be attached in `daemon.rs` (for example in
  `BugLoop::new`), as `b42d/src/main.rs` and `github.rs` are outside this
  story. `LiveReverter::from_host` needs a `git_base`, which neither
  `BugLoop::new` nor the `CodeHost` port gives today. No test covers the live
  port or the removal of a container.
- Code disagrees with code: `decide.rs` writes `item_case` as
  `protected-path`, `review::case_name` says `protected`. The tests use
  `protected-path`, as the pass records it.
- The tests mirror the fake's queue entries as rows of `queue_entries` with
  the same ids, and set `ask_item_id` on the entry that asked.
