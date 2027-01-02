# Handoff: 230 limits, Build

## State

- Readings, plan window, expected usage and limit hold are per agent
  (migration 0065 adds `plan_usage_readings.agent`).
- The runner asks: reported limit, then budget (billed) or own window.
- `b42d` reads every routed CLI with its own window; `plan_agent()` is gone.
- `HoldGate` (wire `routing.rs`) is the daemon's gate, by the routed agent.
- CI rejected the first commit; its log excerpt points at
  `cargo fmt --check`. The code is now formatted, with no other code change.
- Passed after that: `cargo fmt --check`, clippy with `-D warnings`, the
  doctests, and 2040 tests (2 skipped) of `b42-store`, every crate that
  depends on it and `b42-inbox`.
- `CARGO_HOME` of the step was not writable; cargo used `/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: a reading without a run is Claude's.
- ASSUMPTION: a CLI that claims usage readings but has no usage query (the
  adapter contract forbids it) is judged by Claude's window, as before. Two
  existing tests need this.
- ASSUMPTION: a CLI that counts its runs (plan login, F404) keeps its count
  of runs, and a reported limit holds it too.
- ASSUMPTION: budgets need no change: `judge_billed` already keys by id.

## Owner answers

- The note of the retry: `settings.rs` stays unchanged (bug #472); the answer
  on inbox item 736 is withdrawn. Commit each part when its tests pass.

## Next

- `gate.rs` (`RegistryGate`) is outside the paths and now used by tests only.
  It does not see the limit of a billed CLI; `HoldGate` does.
- `first::waits_for` (the shown wait reason) is outside the paths and still
  names nothing of another CLI's limit.
- Billed runs now have null `plan_usage`, so the milestone report counts them
  as unknown.
