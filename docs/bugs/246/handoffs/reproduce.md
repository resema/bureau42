# Bug #246: reproduce handoff

## State

Two tests in `crates/b42-wire/tests/bug246.rs` show the bug. Both fail on the
current code. No product code is changed.

- `bug246_a_red_bug_whose_issue_was_completed_is_done_without_a_fix_run`: the
  issue is closed as `completed` between two passes. The next pass still runs
  Fix (runs are `reproduce`, `fix`).
- `bug246_a_recorded_bug_whose_issue_was_not_planned_is_dropped_without_a_run`:
  the issue is closed as `not_planned` before the first tick. Reproduce still
  runs.

The tests use the real GitHub adapter over a scripted `gh`, with the other
ports faked. The `IssueForge` port has no way to ask how an issue was closed,
and `Fake` cannot say it either.

`cargo fmt --all --check` and clippy on the new test (`-D warnings`) are clean.
Only the two new tests were run, not the whole workspace.

## Assumptions

- ASSUMPTION: the fix reads the issue with `GET repos/<repo>/issues/<n>` (REST
  `state` and `state_reason`). The scripted `gh` answers only that and the list
  of open bugs. A fix that reads it another way must add a route to the test.
- ASSUMPTION: the reason is in `Bug::detail` and names GitHub's reason:
  `completed`, or `not planned` / `not_planned`.
- ASSUMPTION: a `dropped` bug may stay as it is today (state `exception`) or
  become a new state `dropped`. The test accepts both.
- ASSUMPTION: the tick that sees the closed issue returns `Stopped`.

## Owner answers

none

## Next

- Today "dropped" is marked by `detail == "dropped"` (`lane.rs`, and the filter
  in `open_bugs` in `crates/b42-wire/src/daemon.rs`). That leaves no room for a
  reason, so the fix has to change the marker or add a state.
- `Fake` in `crates/b42-bug/src/fakes.rs` needs an answer for whatever the fix
  adds to `IssueForge`.
- The daemon's `poll` does not tick `recorded` or `red` bugs; `sweep` does. The
  check has to come before any step on both paths.
- QUESTION: If the issue is closed while the bug has an open pull request or a
  queue entry, should the lane also close or cancel them, or only stop the bug
  and leave them? No test covers this.
- QUESTION: If the issue is closed as completed after the bug's own pull request
  merged, should the bug go to `done` at once, or still wait for CI on main and
  report a red run? No test covers this.
