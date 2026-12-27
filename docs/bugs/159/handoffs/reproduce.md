# Handoff: reproduce #159

## State

Three new tests fail on this branch, each because the run ends as `timeout`.
No product code changed. `cargo fmt --check` and clippy on the new tests pass.
Only the new tests were run, not the whole workspace.

- `crates/b42-runner/tests/usage_limit.rs`: a headless run whose first lines
  are the limit message, and an interactive run that hits it after a tool call.
  Both want the reason `usage-limit` before the 5 s step limit.
- `crates/b42-wire/tests/usage_limit.rs`: `AgentRunner::execute` wants
  `PlanWindowHeld` for the run that hits the limit and for the next pass before
  the reset, with only one container start.

## Assumptions

- ASSUMPTION: the reason is named `usage-limit`; the issue names no string.
- ASSUMPTION: both messages are `assistant` lines with the model `<synthetic>`.
  The exact JSON (`stop_reason`, zero usage, ids) is made up, not copied from
  runs 195 or 196.
- ASSUMPTION: the same line form appears in the headless stream and in the
  interactive session file.
- ASSUMPTION: the fix reports the limit to the lanes as `PlanWindowHeld`
  (SYS-38), which already leaves the item as it is, with no Inbox item.
- ASSUMPTION: the reset time has the form `resets 10pm (UTC)`. The wire test
  builds it about two hours ahead of the current time.

## Owner answers

none

## Next

The fix has to cover more than these tests check:

- A step that starts again after the reset is not tested: the reset time has
  only clock form, and there is no fake clock.
- The wire test expects no second start. A fix must also keep the limited run's
  row from refusing the later rerun as `same input` (SYS-9).
- The visible reason and reset time (expectation 4) are not tested.
- An unreadable reset time (expectation 3, second half) is not tested.
- "Keep": `sys8_wall_timeout_kills_the_container_and_fails` covers a slow run.
  No test yet covers a quote of the message in agent text or a tool result;
  add one with the fix, matching on the model `<synthetic>`.
- #145 touches the same code around the guard.
