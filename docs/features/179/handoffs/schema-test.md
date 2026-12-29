# Handoff: Test 179/schema

## State

- Only `crates/b42-store/tests/schema.rs` changed, plus this file. No stubs.
- `sys12_migrations_create_all_tables` now lists `auto_decisions`,
  `auto_left`, `auto_mode` and `auto_undos`.
- New tests, all with the prefix `f179_`:
  - `an_answer_is_the_owners_by_default_or_bureau42s`
  - `a_decide_run_has_no_owner_and_every_other_step_needs_exactly_one`
  - `auto_mode_is_one_row_of_period_times_and_list_opened`
  - `a_decision_is_recorded_with_all_it_holds`
  - `an_item_left_to_the_owner_is_stored_with_period_and_why`
  - `an_undo_is_stored_with_state_revert_pr_and_failure`
  - `a_record_stays_after_its_item_and_its_run_are_deleted`
- Ran `cargo nextest run -p b42-store --profile ci`: 54 passed, 8 failed, 1
  skipped. The 8 failures are the changed test and the 7 new ones. They fail
  on the missing tables, the missing column or the `step_runs_one_owner`
  check. The rest of the workspace was not run.
- `cargo fmt --check` and `cargo clippy --tests` are clean for `b42-store`.
- No scenario of the feature's acceptance demo passes through this story
  alone, so there is no test for one.

## Assumptions

The story names the data, not the columns. The tests fix these names.

- ASSUMPTION: `auto_mode` has `period`, `on_since`, `ends_at`,
  `switched_off_at` (nullable) and `list_opened_at` (nullable). A second
  insert of those five is refused. The migration may seed the row or not.
- ASSUMPTION: `auto_decisions` has `number` (given by the database, rising),
  `period`, `item_id`, `item_case`, `thing`, `asked`, `answer`, `note`,
  `why`, `undo`, `critical`, `head`, `fingerprint`, `run_id`, `decided_at`,
  `review` and `unmark_asked`.
- ASSUMPTION: `review` is null, `kept` or `undone`. `unmark_asked` is a
  boolean. `asked` is one text.
- ASSUMPTION: the tests store `intent` as `item_case`.
- ASSUMPTION: `auto_left` has `item_id`, `period` and `why`.
- ASSUMPTION: `auto_undos` has `decision` (the decision's `number`), `state`,
  `revert_pr` (nullable) and `failure` (nullable). A new request has the
  state `requested`.
- ASSUMPTION: `period` in `auto_decisions` and `auto_left` needs no row of
  `auto_mode` with that period. The tests insert them without one.
- ASSUMPTION: `inbox_items.answered_by` refuses any value but `owner` and
  `bureau42`.
- ASSUMPTION: a `decide` run with an owner is left open: no test asserts
  whether it is accepted.

## Owner answers

none

## Next

- Add one migration, the next free number is `0045`, with `auto` in its name.
- The tests insert only the columns listed above. Any further column needs a
  default or must be nullable.
- A check on `item_case`, `review` or `state` must allow the values above.
- `item_id` and `run_id` of a record must not block or cascade a delete: use
  no foreign key, or `on delete set null` on a nullable column.
- Deleting an item or a run that a record names must succeed, and the record
  must stay.
- Not tested: `auto_left` must not block the delete of a superseded `deploy`
  item either. Its reference to the item needs the same care.
- `step_runs_one_owner` and `step_runs_step_check` both need to change.
- `ADR-0034` adds no data beyond the four tables: an undo is the request in
  `auto_undos`.
