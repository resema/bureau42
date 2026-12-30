# Handoff: reproduce #229

## State

I added `crates/b42/tests/bug229.rs` and changed no product code. Two tests
route `reproduce` to Codex through `[agent]`, run it with `FakeRuntime` and
the Codex fixture, then read the run back. All three tests fail:

- `bug229_the_run_row_names_the_agent_and_model_it_was_routed_to`: the row
  has no `agent` (`None`, expected `Some("codex")`).
- `bug229_step_follow_renders_with_the_adapter_of_the_runs_agent`: the built
  `b42 step follow` prints only `== run 1 succeeded`, no transcript lines.
- `bug229_only_the_registry_and_the_claude_adapter_name_the_claude_adapter`:
  `crates/b42/src/main.rs` names `b42_agent_claude::`.

I ran `cargo nextest run -p b42 --test bug229 --profile ci`, `cargo fmt
--check` and clippy on this test (both clean). I did not run the whole
workspace suite.

## Assumptions

- ASSUMPTION: the new `step_runs` column is named `agent` and holds the
  adapter id (`codex`, `claude`, `fake`).
- ASSUMPTION: the existing `model` column is enough for "the model it was
  routed to"; the test expects the routed model there.
- ASSUMPTION: the third test is an acceptable form of the CI check in
  Expected 3. It scans `crates/*/src` only, leaving out `b42-agents` and
  `b42-agent-claude`; tests may still name the Claude adapter.

## Owner answers

The owner's note of 2026-12-28, from the issue: no vendor lock-in; every
agent on equal footing. No other answers were used.

## Next

- Record the id of the agent in `run_step` (`crates/b42-runner/src/runner.rs`,
  the insert into `step_runs`); both the daemon and `b42 step run` go there.
- `b42 step follow` needs a lookup of an adapter by the recorded name. The
  `Registry` builds only the adapters the current table names, so a run of an
  agent that was since removed from the config must still resolve. `fake` is
  not known to the registry.
- Rows written before the migration have no agent. Whether to fill them with
  `claude` or leave them unknown is for the fix to decide and state; runs
  routed to Codex before the fix would be mislabelled by a `claude` fill.
- I found no report that reads transcript files. Typed text is decoded during
  the run by the run's own adapter.
- `crates/b42-runner/tests/follow.rs` calls `follow` with an adapter; a change
  of that signature touches it.
