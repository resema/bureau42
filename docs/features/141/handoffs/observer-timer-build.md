# Handoff: Build of observer-timer #141

## State

- `crates/b42/src/observer.rs`: new `start()`. It runs a task that calls `pass`
  after one minute and then once a minute, with one `Memory`, the herdr toast
  notifier and `b42_store::database_options`. Each line goes to stderr with its
  newline in one write, and a failed write is ignored.
- The task has its own current-thread tokio runtime on its own thread. So a
  blocked pass cannot hold up `b42d`, and the exit of `b42 supervise` does not
  wait for a Keychain read that is still running.
- `crates/b42/src/supervise.rs`: `command` calls `observer::start()` once,
  before the first start of `b42d`. A failure to start it is said on the pane
  and `b42d` runs anyway.
- No test file was changed.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1023 run, 1023 passed, 1 skipped.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D
  warnings` are clean.
- Not tried against a real herdr, Keychain or `b42 up`. The acceptance demo
  scenarios ran only as the tests with fakes.
- A second Build run on 2026-12-27 found this work committed (078794f) and
  changed no code. It ran again: the workspace tests (1023 passed, 1 skipped),
  the doc tests, `fmt` and `clippy`, all clean.
- The CI output given with both runs is timed 08:01, before 078794f (08:15).

## Assumptions

- ASSUMPTION: "a task of its own" may be a task on a runtime and thread of its
  own.
- ASSUMPTION: the observer ends with the process. Nothing stops it in order, so
  an exit during a pass can cut it off: an open transaction is rolled back, and
  a toast not yet shown for a committed item is lost.
- ASSUMPTION: after the host slept, one pass runs and the missed ones are
  dropped.
- ASSUMPTION: "each pane line" means the observer's lines. The lines of
  `b42 supervise` itself and of `b42d` are written as before.
- ASSUMPTION: the CI output given with this story shows no failure besides the
  expected red tests. The part shown is the log of the Postgres service and the
  cleanup of the job.

## Owner answers

none

## Next

- A `herdr` that hangs on a toast stops all later passes, and no line says so
  apart from the missing sign of life. `b42d` is not affected. A time limit on
  the toast belongs in `crates/b42-inbox/src/notify.rs`, outside this story.
- A Keychain read that never returns leaves one thread and one `security`
  process behind at each pass. They can outlive `b42 supervise` as processes.
