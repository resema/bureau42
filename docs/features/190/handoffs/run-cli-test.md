# Handoff: story run-cli, Test step

## State

Nine tests are written. No production code and no stubs.

- `crates/b42-store/tests/schema.rs`:
  `run_cli_step_runs_has_the_agent_and_cost_columns`
- `crates/b42-store/tests/usage.rs`:
  - `run_cli_a_running_codex_row_changes_nothing_the_guard_reserves`
  - `run_cli_a_finished_codex_row_changes_nothing_expected_of_a_claude_step`
  - `run_cli_used_pu_counts_claude_rows_only`
  - `run_cli_a_hit_usage_limit_holds_for_claude_rows_only`
  - `run_cli_a_row_from_before_the_migration_counts_as_claudes`
- `crates/b42-runner/tests/runner.rs`:
  - `run_cli_a_run_has_its_cli_while_it_is_running`
  - `run_cli_a_claude_run_records_claude_and_no_cost`
  - `run_cli_codex_runs_take_nothing_from_claudes_window` (the acceptance
    demo's scenario of that name, at the level of the runner)

On the full run of the workspace these nine fail, each because the new
columns do not exist. The other 1268 tests pass, 3 are skipped.

## Assumptions

- ASSUMPTION: the migration's number is above 49. The test of old rows
  applies the migrations up to 49 first.
- ASSUMPTION: `cost_usd` is `numeric` or `double precision`.
- ASSUMPTION: nothing is asserted on the default or nullability of
  `cost_estimated`, or on its value for a Claude run. The spec names only its
  type. An insert that omits it must work.
- ASSUMPTION: an insert that omits `agent` and `cost_usd` gives a Claude row
  with no cost.
- ASSUMPTION: the other acceptance scenarios of #190 belong to later stories.
  `crates/b42-acceptance/tests/f190.rs` is outside this story's paths.

## Owner answers

none

## Next

- The readers to filter are all in `crates/b42-store/src/usage.rs`: `used_pu`
  in `window_on`, the hold in `limit_hold_on`, and both the history and the
  rows in flight in `guard`.
- Filter the history before `row_number()`. Otherwise newer Codex runs push
  Claude's runs out of the last 20.
- The insert in `run_step_with_window` must bind `agent.id()`. The runner test
  uses its own adapter, `OtherAgent` with id `other-cli`, so the column
  default does not pass it.
