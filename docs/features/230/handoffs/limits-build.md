# Handoff: 230 limits, Build

## State

- Readings, plan window, expected usage and limit hold are per agent
  (migration 0065 adds `plan_usage_readings.agent`).
- The runner asks: reported limit, then budget (billed) or own window.
- `b42d` reads every routed CLI with its own window; `plan_agent()` is gone.
- `HoldGate` (wire `routing.rs`) is the daemon's gate, by the routed agent.
- Passed: tests of `b42-store` (before the later parts, unchanged since),
  `b42-runner`, `b42-wire`, `b42d`. `b42-agents` passed before the last fix.
- Not run here: `b42`, `b42-board`, `b42-feature`, acceptance; CI does.
- `CARGO_HOME` of the step was not readable; tests used `/tmp/cargo-home`.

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
