# Handoff: Build of observer-pass #141

## State

- `crates/b42/src/observer.rs`: `pass` and `Memory` are written. No `todo!()`
  is left.
- `crates/b42/src/stuck.rs`: `b42 stuck` and the observer now share `read`
  (connect and look), `within` (the 10 s limit) and `why` (error as one line).
  `Look` has a new field `at_shown`, the time of the look as a line shows it.
  The output of `b42 stuck` is meant to be unchanged.
- `crates/b42/src/lib.rs`: unchanged by this step.
- `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 990 tests run, 990 passed, 1 skipped.

## Assumptions

- ASSUMPTION: the 10 s limit covers connect and look. The writes and the close
  have a second limit of 10 s, so that a locked table cannot hold a pass.
- ASSUMPTION: a failed write is not a failed look. The pass shows its lines,
  adds `observer: cannot write its items: <why>` before the sign of life and
  remembers the look. The next pass tries the writes again.
- ASSUMPTION: the pane compares by key and `since`, as `stuck_things` does. A
  thing stuck since another time shows as stuck and as cleared in one pass.
- ASSUMPTION: the wording of the lines, titles (`Stuck: <line>`), bodies,
  toasts (title and the stuck line) and the close note.
- ASSUMPTION: the toast is shown on the async thread, as `Notifier` is
  borrowed. A `herdr` that hangs would hold the pass, past the limit too.

## Owner answers

none

## Next

- The timer (story `observer-timer`) keeps one `Memory`, calls `pass` with
  `b42_store::database_options` and prints the lines. `pass` never returns an
  error.
- The reviewer may want to look at the blocking toast (see Assumptions) before
  the pass runs inside the supervisor.
- A connect closure that never returns leaves its blocking thread behind, one
  per pass, and a runtime waits for such threads when it shuts down.
