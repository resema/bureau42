# Handoff: story `runs` of feature #234, Test

## State

- `crates/b42-runner/tests/pause.rs` has 7 tests with the real `run_step` and
  a fake runtime: no run row and nothing cloned while paused, the `no note`
  text, a pause set between the clone and the reservation, exit code 3 of
  `b42 step run`, a run in flight, the same request after resume, and the rerun
  of a run that failed before the pause.
- `crates/b42-wire/tests/pause_wait.rs` has 4 tests: the refusal is a
  `PlanWindowHeld` wait, the bug lane's rerun waits and runs after resume, and
  the log lines of the bug lane and the feature lane.
- All 11 fail today, because nothing refuses a paused run and the two log
  lines name the plan window.
- No stubs. No production code and no existing test changed.
- `cargo fmt --all --check` is clean, and so is clippy with `-D warnings` on
  the tests of `b42-runner` and `b42-wire`. Only the new tests were run.

## Assumptions

- ASSUMPTION: the refusal's `to_string()` and the wait's text are exactly
  `bureau42 is paused since <time>: <note>`, with no `waiting: ` before it.
- ASSUMPTION: the variant's name is `Paused`. The tests read it from the
  `Debug` output, so its fields are free.
- ASSUMPTION: the log lines still begin `b42d: bug ` and `b42d: feature `. The
  rest is free, if it holds the wait's text and neither `plan window:` nor
  `for the plan window`.
- ASSUMPTION: a rerun has new input, as the lanes add the error to the prompt.
  An identical request after a failed run stays `SameInput` (SYS-9), with or
  without a pause.
- ASSUMPTION: `exits 3` is proven through `b42_runner::cli::run`, which gives
  the exit code of `b42 step run`. The binary itself is not started.

## Owner answers

none

## Next

- Add `RunnerError::Paused` with `Pause::text()` as its text, and add it to the
  wait arm in `crates/b42-wire/src/agent.rs`.
- In the reservation transaction, read the pause after `usage::guard` has taken
  the lock, on that transaction, as the deploy hold is read.
- The early check must come before `workspace::prepare`.
- The log lines are in `tick` of `daemon.rs` and `tick_feature` of
  `features.rs`.
- `sched.rs` belongs to story `scheduler` and is not tested here.
