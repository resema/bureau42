# Fix #143: a running step no longer stalls the other bugs

## State

- The fix is in `crates/b42-wire/src/daemon.rs`. No test file changed.
- A pass that finds a repository's lane still running now wakes it. It still
  starts no second task for that repository.
- The woken lane records new `bug` issues and ticks its other bugs, beside the
  running agent step, in the same task and under the same advisory lock.
- Agent steps still run one at a time: only the main sweep ticks a bug in
  state `recorded` or `red`. The wake-up polls stop before those states.
- A per-bug claim keeps the two sides from ticking the same bug at once.
- After `b42-postgres`,
  `cargo nextest run --workspace --profile ci --no-fail-fast` had 941 tests
  passed and 1 skipped, including both `bug143_` tests.
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.

## Assumptions

- ASSUMPTION: a bug in `recorded` or `red` may wait for the running step even
  if it would only be closed because its test is already green (SYS-54). That
  check is part of the same tick as the step.
- ASSUMPTION: the feature lane is out of scope; the issue names bugs only. It
  was not changed.

## Owner answers

none

## Next

- A bug whose owner answer is `retry` leaves `exception` at the next pass, but
  its agent step still waits for the running one.
- A bug that reaches `recorded` or `red` during a step gets its own step when
  the main sweep reaches it, or at a pass after the lane run ends.
- The change was tested with fakes only, not against a running daemon.
