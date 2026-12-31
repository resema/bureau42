# Handoff: story `runs` of feature #234, Resolve

## State

- Merged `origin/main` into `story/234/runs`. Two files were in conflict:
  `crates/b42-runner/src/runner.rs` and `crates/b42-wire/src/agent.rs`.
- Main added a budget check for CLIs billed per token (SYS-120). The run's
  reservation now judges the budget or the plan window first, as on main, and
  then calls this story's `refuse_stopped` (deploy hold, then pause). The check
  before cloning merged without conflict and still comes first.
- In `agent.rs` both `RunnerError::Budget` and `RunnerError::Paused` map to the
  wait `PlanWindowHeld`.
- `cargo nextest run --profile ci` for `b42-runner`, `b42-wire`, `b42`,
  `b42-agents`, `b42d` and `b42-acceptance`: 575 passed, 1 skipped, none
  failed. `cargo fmt --all --check` and `cargo clippy` with `-D warnings` for
  `b42-runner` and `b42-wire` are clean.

## Assumptions

- ASSUMPTION: a pause set between the first check and the reservation, on a
  billed run with no budget room, may end as the budget's refusal instead of
  `Paused`. Main orders the deploy hold the same way, and nothing starts.

## Owner answers

The owner's note on this rerun:

```text
Claude on the owner's behalf (delegation to ~12:30 CET): resolve the conflict
with the new main (several stories merged this morning); keep this story's
pause check and what main added. Lint the handoffs before pushing (bug #357).
```

## Next

- Nothing is open for the owner.
- No test covers a paused run of a CLI billed per token. By the code, it is
  refused by the same check as other runs.
