# Handoff: fix #229

## State

- Migration `0050_run_agent.sql` adds `step_runs.agent` (nullable text).
- `run_step` records the adapter's id there. The `model` column already held
  the routed model.
- `b42 step follow` reads the run's agent and takes its adapter from
  `b42_agents::recorded_agent`, whatever the current `[agent]` table names.
- `b42` no longer depends on `b42-agent-claude`.
- The three `bug229` tests pass. So do the tests of the changed crates and
  their dependents (369 passed, 1 skipped; then 892 passed, 2 skipped).
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --check` are clean.
- I found no other reader of a transcript file. Typed text is decoded during
  the run by the run's own adapter and stored as text for the rerun.

## Assumptions

- ASSUMPTION: rows from before the migration keep a null agent, so that no
  run is labelled with a guess. `b42 step follow` renders them with Claude's
  adapter, as before. A comparison between agents should leave them out or
  show them as unknown.
- ASSUMPTION: a recorded agent without an adapter is an error in
  `b42 step follow`, not a fallback to Claude. This includes `fake`, which
  only tests use and the registry does not know.
- ASSUMPTION: the `bug229` source scan, which CI runs with the tests, is
  enough as the check of Expected 3.

## Owner answers

The owner's note of 2026-12-28, from the issue: no vendor lock-in; every
agent on equal footing. No other answers were used.

## Next

- Runs routed to Codex before this fix have a null agent, so their panes
  still decode as Claude's.
- This change records the agent; no report splits the four measures by agent
  yet.
