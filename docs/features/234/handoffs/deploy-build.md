# Handoff: story `deploy` of feature #234, Build

## State

- `pause::carry_over(from, to)` is written. It replaces the pauses of `to`
  with those of `from` in one transaction and sets the sequence of `id`.
- `restore_live` calls it between the two renames, through the new
  `Deploy::carry_pause`, which closes both connections before the second
  rename. A failed copy fails the rollback; the hold stays.
- A run that died between the renames copies again.
- Deploy code writes the pause in no other place.
- The nine tests of `crates/b42/tests/deploy.rs` pass with a temporary
  `docker` stand-in outside the repo, as this container has no Docker. Without
  it they return early. The tests of `b42-store` pass.

## Assumptions

- ASSUMPTION: the columns copied are those both databases have. A column only
  `to` has gets its default, so an older or renamed column does not stop the
  rollback for good.
- ASSUMPTION: without a `<db>_failed` database there is nothing to copy, and
  the restored database takes the live name as before. An existing test (dead
  between the renames) drops it.
- ASSUMPTION: a rollback without a restore (no migration ran) copies nothing,
  as the live database stays.

## Owner answers

none

## Next

- After a failed copy there is no live database until `b42 deploy <sha>` is run
  again: the live one is `<db>_failed`, the backup `<db>_restore`. This follows
  from the order in the spec. `b42 deploy --abandon` refuses in that state.
- For the same reason the failed rollback raises no Inbox item: there is no
  database to write it to. The error and the deploy log say why.
