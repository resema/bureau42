# Handoff: Build of story `registry`, feature #230

## State

- `crates/b42-agents/src/lib.rs` has one list of adapters, `adapters()`, one
  line each. Names come from `AgentCli::id`. `Registry::adapter`,
  `Registry::names`, the routing table, `recorded_agent` and the unknown name
  error all read that list. The private `adapter(name)` is gone.
- `DEFAULT_MODEL` and `DEFAULT_EFFORT` left `b42-runner/src/spec.rs`.
  `StepSpec::new` and `b42 step run` leave both empty.
- The runner fills an empty model or effort from the adapter's `defaults` at
  the top of `run_judged`, which `run_step`, `run_step_with_window` and
  `run_step_past` share. That is before the budget's judgment, the input hash
  and the run's row.
- The typed text of an earlier run is now added to the same copy of the
  request, instead of to a second copy.
- The help of `b42 step run` names no model and no effort.
- Ran `b42-agents`, `b42-runner`, `b42-wire`, `b42`, `b42d`, `b42-auto` and
  `b42-acceptance`: 750 passed, 1 skipped.
- Clippy with `-D warnings` on `b42-agents`, `b42-runner` and `b42-wire`
  passed, and so did `cargo fmt --all --check`. No `todo!()` of the Test step
  is left.

## Assumptions

- ASSUMPTION: `Registry::route` still gives `None` for a Claude step with
  nothing named, and the runner fills it from Claude's `defaults`. A unit test
  in `lib.rs` asserts `None`. Every other adapter gets its `defaults` from
  the route, as Codex did before.
- ASSUMPTION: an empty model or effort, from any caller, means "not named".
  Codex's default model is empty and stays empty.
- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests
  here. The set `/home/claude/.cargo` is not writable, and crates were missing
  from it.

## Owner answers

Owner's note:

```text
Cause was the Codex tokens-per-minute limit (bug #403); steps run on Claude
again, so retry once.
```

## Next

- A new adapter is one line in `adapters()`.
- `RegistryGate` in `b42-wire` reads the route's model for a billed CLI. Claude
  is not billed per token, so its `None` there changes nothing today. If it
  ever is billed, the gate has to take the adapter's default too.
