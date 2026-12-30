# Test bug-lane of #188: handoff

## State

- Ten failing tests in `crates/b42-wire/tests/first_lane.rs` (new). They call
  `run_lane` on a TestSchema with fake ports. No stub, no production code and
  no existing test changed.
- Covered: #2 is ticked first, also when intake fails, and another
  repository's lane run leaves it alone; the choice stays after a wait
  (`recorded` and `red`), while `reproducing` and after going back to
  `recorded`; it is deleted for a done, dropped or exception bug (before the
  run and by its tick) and after another error (runner error, unreadable
  `bureau42.toml`); the deletion is logged with the bug and why.
- `cargo nextest run --workspace --profile ci`: 1268 passed, 10 failed (the
  new ones), 3 skipped. `cargo clippy -p b42-wire --all-targets` is clean.
- All ten passed against a throwaway version of `daemon.rs`, since reverted.
- No scenario of the feature's acceptance demo is met by this story alone:
  each needs `b42 bug start`, the board, the Plan tab or the hold on other
  runs.

## Assumptions

- ASSUMPTION: "ticked first" also holds for a chosen `reproducing` bug: if
  that tick takes it back to `recorded`, its step is asked for before any
  other bug's.
- ASSUMPTION: a failing CI poll of a chosen `reproducing` bug keeps the
  choice, as it is not the tick that should start a step (arc42 06 names the
  `recorded` or `red` bug).
- ASSUMPTION: a wait is `PlanWindowHeld`, which the runner also returns for a
  deploy hold and a usage limit.
- ASSUMPTION: the log line goes to stderr, as one line holding the issue
  number, `bug <id>` or `bug #<id>`, and the reason: `done`, `dropped`,
  `exception` or the error's text.
- ASSUMPTION: "under its claim" has no test of its own. A poll skips
  `recorded` and `red` bugs anyway, so no behaviour I could reach shows it.
- ASSUMPTION: the result of `run_lane` when intake fails is not pinned.

## Owner answers

none

## Next

- Tick the chosen bug under its claim before `lane.intake` in `sweep`.
- The fake runner does not delete the choice when a run is recorded (the real
  one does), so the tests delete nothing on a successful start.
- `a_deleted_choice_is_logged_with_the_bug_and_why` runs the test binary again
  once per case, to read its stderr.
