# Handoff: Build 179/schema

## State

- Added `crates/b42-store/migrations/0045_auto_mode.sql`. No other code
  changed.
- It creates `auto_mode`, `auto_decisions`, `auto_left` and `auto_undos`, adds
  `inbox_items.answered_by`, and lets step `decide` run without an owner.
- The build was complete from an earlier attempt. The last attempt was
  rejected with "The Build step produced no commit". Nothing was rebuilt, and
  this update changes only this handoff.
- Checked now: `b42-postgres`, then
  `cargo nextest run --workspace --profile ci`: 1154 passed, 1 skipped.
- Also passed: `cargo fmt --all --check` and
  `cargo clippy -p b42-store --all-targets -- -D warnings`. Clippy was not run
  on the other crates.
- This update is committed, not pushed: the step's instructions say not to
  push.

## Assumptions

- ASSUMPTION: the column names and values listed in `schema-test.md` stand.
- ASSUMPTION: `auto_mode` is not seeded. The first switching on makes the row,
  so a reader must expect no row.
- ASSUMPTION: a `decide` run with a bug or a feature is refused.
- ASSUMPTION: `item_id` in `auto_decisions` and `auto_left` has no foreign key,
  so it can name a deleted item. `run_id` is set to null when its run is
  deleted.
- ASSUMPTION: `note`, `head`, `fingerprint` and `run_id` may be null.
- ASSUMPTION: `auto_left` has one row per item and period.
- ASSUMPTION: `auto_undos` has one row per decision, which must exist. A second
  try updates that row.
- ASSUMPTION: `auto_undos.state` has no check, as the states are not named yet.
- ASSUMPTION: `item_case` has no check, as the cases belong to the rules.

## Owner answers

Both are carried over from the handoffs of earlier attempts.

- The build ran past 1200 s: build and test only the crates this story touches,
  then commit and push, then write the handoff. The handoff is in the same
  commit as the code, as the step requires, and nothing was pushed. This was
  the answer for the earlier attempt.
- The story is already built (90fee0b): do not rebuild it, check that
  `cargo build --workspace` and `cargo nextest run -p b42-store` pass, and
  commit only an update of this handoff, so the lane goes on to CI.

## Next

- arc42 05 "Data of auto mode" does not name the time the list was last opened,
  the note or the removal of the unconfirmed mark. The story's spec does, and
  the migration follows the spec. The document may need those added.
- `auto_decisions` has no repository column, as neither the spec nor arc42 05
  names one. `thing` has to tell repositories apart, or limits and undos could
  mix up `feature #1` of two repositories once the item is deleted.
- A `decide` run has null `bug_id` and `feature_id`. Code that reads
  `step_runs` and expects an owner has to handle that.
- No unique key covers `decide` runs, so the same input can run twice (SYS-9).
