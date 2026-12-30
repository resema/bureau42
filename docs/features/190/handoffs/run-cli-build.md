# Handoff: story run-cli, Build step

## State

- Migration `0050_run_cli.sql` adds `step_runs.agent` (text, not null, default
  `claude`), `cost_usd` (double precision, null) and `cost_estimated`
  (boolean, not null, default false).
- `run_step_with_window` writes the adapter's id into `agent` in the insert.
- In `crates/b42-store/src/usage.rs`, `used_pu`, the hold of a hit usage limit,
  the expected usage and the in-flight sum read only `agent = 'claude'` rows.
- The workspace tests pass (1277, 3 skipped), and so do `cargo fmt --check` and
  `cargo clippy --all-targets -D warnings`.

## Assumptions

- ASSUMPTION: 50 is the next free migration number. Branches not in this clone
  were not checked for one with the same number.
- ASSUMPTION: `cost_usd` is `double precision`.
- ASSUMPTION: `cost_estimated` is not null and false by default. The spec names
  only its type.
- ASSUMPTION: nothing writes `cost_usd` or `cost_estimated` in this story.

## Owner answers

none

## Next

- The guard itself is unchanged in whom it judges: a Codex run still waits
  while Claude's window is full or unread, or Claude's usage limit is hit. It
  only takes no room from Claude runs. Routing the guard by CLI is left to a
  later story of #190.
- Other sums of `plan_usage` still read every row: `b42-store/src/shipped.rs`
  and the feature costs in `b42-board/src/db.rs`. They are outside this story's
  spec, and the latter is outside its paths.
