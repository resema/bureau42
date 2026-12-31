# Handoff: story story-gate, Test step

## State

- 14 new tests fail at the `todo!()` stubs.
- `crates/b42-feature/tests/sched.rs`: 7 tests `gate_*` with a fake gate
  (cap, held Test and Resolve, one log line per pass and reason, F188 in the
  scheduler). Lines were only added.
- `crates/b42-wire/tests/gate.rs` (new): 7 tests of the real gate alone, under
  the scheduler (the expired reading, `waiting_stories_do_not_block_codex`) and
  in the runner (`a_waiting_bug_put_first_holds_no_codex_run`).
- Stubs:
  - `crates/b42-feature/src/ports.rs`: trait `StepGate`
  - `crates/b42-feature/src/sched.rs`: `Scheduler::with_gate`
  - `crates/b42-wire/src/gate.rs` (new): `RegistryGate`
  - `crates/b42-wire/src/lib.rs`: `pub mod gate;`
  - `crates/b42-wire/src/agent.rs`: `AgentRunner::execute_gated`
- Run: the tests of `b42-feature`, `b42-wire`, `b42`, `b42-board`, `b42d` and
  `b42-acceptance`: 1025 passed, 14 failed (the new ones).

## Assumptions

- ASSUMPTION: the names and signatures of the stubs.
- ASSUMPTION: the gate takes a step only, no feature or story.
- ASSUMPTION: the runner is told about a bug put first through
  `execute_gated(req, model, effort, gate)`. It asks the gate about that bug's
  own step: `Reproduce` in state `recorded`, `Fix` in state `red`, as
  `b42_store::first::waits_for` picks it.
- ASSUMPTION: a gate reason carries what the runner's refusal carries: the share
  as `99 %`, the recorded read error, the budget's name, the model, or
  `names no model`.
- ASSUMPTION: a log line holds the gate's reason word for word.

## Owner answers

- Inbox item 536 (Claude on the owner's behalf, delegation to ~12:30 CET):
  `crates/b42-wire/src/agent.rs` is in the story's paths; keep its change to
  passing the gate's answer to the runner. It is protected, so the merge asks
  again.
- Owner's note on the rejected attempt (same delegation): write the `StepGate`
  stub without `#[async_trait]`.

## Next

- `StepGate::waits` is written as `#[async_trait]` expands it, so it works as
  `dyn StepGate`. You may rewrite it with `#[async_trait]`; the fake gate in
  `sched.rs` already uses `#[async_trait] impl`.
- `RoutedRunner::run` (in `routing.rs`) has to go the same way as
  `execute_gated`, or the daemon's Codex runs stay held by a waiting bug put
  first. No test reaches it: it needs Docker.
- `usage::guard` and `budget::judge` take the plan window's lock. Ask the gate
  outside the runner's reservation transaction, or the two block each other.
- No test covers the daemon giving the scheduler the gate (`features.rs`,
  `b42d`) or the status line of ADR-0053. Both are still part of the story.
- Without a gate the scheduler judges as before; the existing
  `sys38_held_window_starts_nothing_and_is_no_failure` covers that.
