# Handoff: fix for bug #329

## State

- The queue no longer fails an entry when the failed checks of the SHA it waits
  on are all `cancelled` and the pull request's head is now another SHA. It
  starts the entry over with the new head: same PR state, fork and owner
  refusal checks, update from main, policy, then wait for the checks.
- No Inbox item is raised for that case. It is checked before `not_started`, so
  a job cancelled before it ran a step is covered too.
- A cancelled check on a SHA that is still the head is treated as before (not
  started, or red).
- Changed: `crates/b42-queue/src/forge.rs` (new `only_cancelled`, false by
  default), `gh.rs` (its `gh` version) and `engine.rs`.
- `cargo nextest run --profile ci` for b42-queue, b42, b42-wire, b42d and
  b42-acceptance: 405 passed, the bug329 test among them. `cargo fmt --check`
  and clippy on b42-queue are clean.

## Assumptions

- ASSUMPTION: the queue may continue with a head it did not push itself after
  the same checks it uses when the head moves (from the issue).
- ASSUMPTION: if any failed check on the old head ended other than
  `cancelled`, the entry fails as before, even though the head moved.
- ASSUMPTION: restarts for cancelled runs are not limited and do not count as
  the one "head changed" retry of a merge. Each restart needs a newer push.
- ASSUMPTION: GitHub shows the new head on the pull request by the time the
  cancelled check shows. If it lags, the entry fails as before.

## Owner answers

- 2026-12-30, from the issue: «Yes file this as a bug.»

## Next

- QUESTION: Should AGENTS.md get the rule the issue proposes, that a change to
  ci.yml's `concurrency` needs a matching queue test? Not added here.
- `crates/b42-wire/src/github.rs` reads check runs with the same
  `parse_check_runs`. Its behaviour on a cancelled run was not examined or
  changed; this fix covers the merge queue only.
