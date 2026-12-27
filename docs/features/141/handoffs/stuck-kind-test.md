# Handoff: story `stuck-kind` of F141, Test step

## State

- Tests are in `crates/b42-store/tests/schema.rs`. No stubs.
- Changed: `sys12_migrations_create_all_tables` now lists `stuck_things`.
- New:
  - `f141_an_item_of_kind_stuck_with_the_one_option_ok_can_be_inserted`
  - `f141_the_kind_check_adds_stuck_keeps_the_others_and_refuses_unknown`
  - `f141_a_stuck_thing_with_a_null_since_can_be_stored`
  - `f141_stuck_things_has_one_row_per_key_that_refers_to_an_inbox_item`
- `cargo nextest run -p b42-store --profile ci`: these five fail because the
  kind `stuck` and the table do not exist; 41 pass, 1 is skipped. The whole
  workspace was not run.
- No scenario of the acceptance demo can pass with this story alone (they
  need `b42 stuck` or the observer), so none has a test here.

## Assumptions

- ASSUMPTION: the columns of `stuck_things` have exactly the types the spec
  names, in the order `key`, `since`, `inbox_item_id`.
- ASSUMPTION: the test names start with `f141_`, as no SYS id is named for
  this story.

## Owner answers

- Owner's note on the rejected attempt: CI now runs on every commit of main
  (#146), so the base commit has a test report. "Try again."

## Next

- Add `crates/b42-store/migrations/0039_stuck.sql`; 0039 was free.
- The kind check must keep `intent`, `cut`, `question`, `exception`,
  `decision`, `permission` and `deploy`, and add `stuck`.
- `stuck_things.key` is the primary key; `inbox_item_id` is not null and
  refers to `inbox_items (id)`.
- Do not change `KINDS` in `b42-inbox`.
