# Build bug-lane of #188: handoff

## State

- `crates/b42-wire/src/daemon.rs`: the lane run of the chosen bug's repository
  ticks that bug first, under its claim and before intake, and leaves it out
  of the sweep after it.
- A choice is deleted, with a log line naming the bug and why, when the bug is
  `done`, dropped or in `exception`, or when the tick of a `recorded` or `red`
  bug fails with another error than `PlanWindowHeld`. The delete names the
  bug, so a choice the owner made meanwhile stays.
- A bug found in `exception` before its first tick is still ticked by the
  sweep, which reads the owner's answer.
- `cargo nextest run --workspace --profile ci`: 1278 passed, 3 skipped.
  `cargo clippy -p b42-wire --all-targets -- -D warnings` is clean.
- No test was changed.

## Assumptions

- ASSUMPTION: the only wait is `PlanWindowHeld`.
- ASSUMPTION: any other error of a tick that should start a step drops the
  choice, a database error too.
- ASSUMPTION: a bug in `exception` loses the choice even when the owner has
  already answered `retry`.
- ASSUMPTION: a failing intake still ends the lane run after the chosen bug's
  tick, as it did before for all bugs.
- ASSUMPTION: a bug chosen while a lane run is going on may be ticked by that
  run in its usual order. A failure there keeps the choice; the next lane run
  ticks it first and drops it if it fails again.

## Owner answers

none

## Next

- A poll (`poll` in `daemon.rs`) never drops the choice. The next lane run
  does, if the bug is `done` or in `exception` by then.
