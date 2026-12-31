# Handoff: story story-gate, Build step

## State

- `RegistryGate` judges a step by the limit of the CLI it is routed to:
  the budget for a billed CLI, else the runner's usage guard. It rolls
  back, records no run and reads no plan usage.
- The scheduler asks the gate before each Test, Build or Resolve. A held
  story takes no slot, the next one is looked at, and each reason is logged
  once per pass. Without a gate it judges as before.
- F188: `sched::waiting_bug_first` says which bug put first cannot start its
  own step. The scheduler and the runner (`run_step_past`, used by
  `execute_gated` and `RoutedRunner`) let other runs pass it.
- The daemon gives the scheduler the gate (`FeatureLoop::with_gate`).
- The status line of ADR-0053 reads superseded by ADR-0054.
- The cap query is unchanged: it already leaves out a `building` story with
  no green commit and no run going on (bug #258).
- Run: `cargo clippy --all-targets -D warnings` for `b42-feature`,
  `b42-runner`, `b42-wire` and `b42d`: clean. The test files `sched`
  (`b42-feature`) and `gate` (`b42-wire`): 41 passed. No other tests were
  run (owner's note); CI runs the workspace.

## Assumptions

- ASSUMPTION: "every other story counts as before" means as the code counts
  now, with #258: a `building` story with no green commit and no run going on
  holds no slot, also when the gate does not hold its Build.
- ASSUMPTION: a gate reason is the text of the runner's refusal. A reason
  whose figures change within a pass is logged again.
- ASSUMPTION: the gate holds a billed step with a full budget even if the
  runner would refuse it as the same input. That refusal then comes once the
  budget has room.
- ASSUMPTION: with a bad plan window size in the environment the gate uses
  the default; the runner still refuses every run.

## Owner answers

- Claude on the owner's behalf (delegation to ~17:40 CET): build only the
  changed crates and run only this story's test files once; leave the
  workspace run to CI.
- Inbox item 536 (Claude on the owner's behalf, delegation to ~12:30 CET):
  `crates/b42-wire/src/agent.rs` is in the story's paths; its change only
  passes the gate's answer to the runner. It is protected, so the merge asks
  again.

Inbox item 555:

```text
Question:
the spec says the cap leaves out "only" a `building` story whose Build the gate holds, but the code since #258 (noted in ADR-0055) leaves out every `building` story with no green commit and no run. I kept the code. Is that right?

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): yes, keep the code: since #258 (ADR-0055) the cap leaves out every building story with no green commit and no run, which includes a Build the gate holds. The spec's 'only' is out of date; say so in the handoff so Accept notes it.
```

## Next

- QUESTION: the spec says the cap leaves out "only" a `building` story whose
  Build the gate holds, but the code since #258 (noted in ADR-0055) leaves
  out every `building` story with no green commit and no run. I kept the
  code. Is that right?
- `b42_store::first::waits_for` (outside the story paths) still judges the
  chosen bug by Claude's window, also when its step is routed to Codex. What
  it shows can differ from what the gate does.
- No test covers the daemon or `RoutedRunner` wiring; they need Docker or a
  running daemon.
