# Handoff: story `stuck-kind` of F141, Build step

## State

- Added `crates/b42-store/migrations/0039_stuck.sql`; 0039 was free.
- The check on `inbox_items.kind` now takes `stuck` besides `intent`, `cut`,
  `question`, `exception`, `decision`, `permission` and `deploy`.
- New table `stuck_things`: `key` text primary key, `since` timestamptz null,
  `inbox_item_id` bigint not null, referring to `inbox_items`.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 945 tests
  run, 945 passed, 1 skipped.
- `KINDS` in `b42-inbox` is unchanged, as the spec says. No test file changed.
- The CI log given to this step shows inserts of kind `stuck` refused by
  `inbox_items_kind_check`, as expected before this migration existed.

## Assumptions

- ASSUMPTION: the foreign key needs no `on delete` rule, like the other
  references to `inbox_items`.
- ASSUMPTION: `inbox_item_id` needs no unique constraint or index, as neither
  the spec nor arc42 05 names one.

## Owner answers

none

## Next

- The observer must insert its `stuck` items itself: `b42-inbox` still refuses
  that kind, because it is not in `KINDS`.
- `key` alone is the primary key. When the same key is stuck again with another
  `since`, the writer has to update the row, not insert a second one.
