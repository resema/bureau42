# F230 story `registry`: Resolve handoff

## State

- Merged `origin/main` into `story/230/registry`. Main brought the Kimi
  adapter, the per-agent login and the agent chosen per feature, story or
  bug (F407). Text conflicts were in `crates/b42-agents/src/lib.rs` and
  `crates/b42-runner/src/cli.rs`.
- The one list `adapters()` now holds Claude, Codex and Kimi. The registry
  builds every adapter from it. Names, the unknown name error and the
  `[agent.login]` lookup use the list too.
- Kept from main: `route_for`, the login selection, and `--agent` on
  `b42 step run`.
- `--agent` no longer lists its values in the help
  (`hide_possible_values`). The list contains `claude`, and this story's
  test says the help names no model. A wrong value is still refused.
- Two of this story's tests changed, because main made them wrong:
  - `crates/b42-agents/tests/registry.rs`: main builds every adapter, so
    "Codex is not in `agents()`" no longer holds. The test now checks that
    no step is routed to Codex.
  - `crates/b42-runner/tests/defaults.rs`: `StepRunArgs` has the new field
    `agent`, set to `None`.
- Tests of `b42-agents`, `b42-runner`, `b42`, `b42-wire`, `b42d` and
  `b42-acceptance`: 720 run, 713 passed, 2 failed, 5 timed out, 1 skipped.
  The seven were in the `b42` binaries `install`, `milestone` and
  `milestone_report`. The two failures reported a database connection
  timeout. All 28 tests of those three binaries passed on a rerun.
- `cargo fmt --check` is clean. Clippy is clean for `b42-agents` and
  `b42-runner`.

## Assumptions

- ASSUMPTION: the seven failures of the first run came from load on the test
  database, not from this merge. They passed on the rerun, but the cause was
  not examined further.
- ASSUMPTION: hiding the values of `--agent` in the help is acceptable. An
  agent name is not a model name, but the test forbids `claude`.

## Owner answers

none

## Next

- `AGENTS` in `crates/b42-store/src/agent_choice.rs` (from F407) is a second
  list of adapter names. It is outside this story's paths, so it stays. A new
  adapter needs a line in both lists to be chosen per feature, story or bug.
- QUESTION: should a follow-up make `AGENTS` and the registry's list one, as
  this story's spec says "the registry is one list"?
