# Handoff: Cut #141

## State

- Wrote `docs/features/141/stories.toml` with five stories, F141.1 to F141.5:
  `stuck-kind`, `stuck-command`, `stay-after-giveup`, `observer-pass`,
  `observer-timer`.
- F141.1, F141.2 and F141.3 depend on nothing and share no path. F141.4 needs
  F141.1 and F141.2. F141.5 needs F141.3 and F141.4.
- SYS-70 to SYS-79 are each built by at least one story.
- Two existing tests are named to change: the table list in
  `crates/b42-store/tests/schema.rs` and the give-up test in
  `crates/b42/tests/supervise.rs`.
- Decided from reading only. Nothing was run or tested.

## Assumptions

- ASSUMPTION: the look and the command are one story, since all four checks sit
  in one file and could not be built side by side.
- ASSUMPTION: `b42 stuck` leaves out kind `stuck` from F141.2 on, but only
  F141.4 tests it, so that F141.2 need not wait for the migration.
- ASSUMPTION: `KINDS` in `crates/b42-inbox/src/store.rs` stays as it is; the
  observer inserts its items itself.
- ASSUMPTION: no manifest or lock file changes: `b42` already depends on what
  the feature needs.
- ASSUMPTION: the test of F141.5 may take more than a minute, since it waits
  for the first look.
- ASSUMPTION: the assumptions of the feature document, ADR-0023 and the Design
  handoff hold.

## Owner answers

- The owner's note of 2026-12-26, as the Shape and Design handoffs quote it: an
  observer in `b42 supervise`, shown on the daemon pane, raising Inbox items; it
  repairs nothing; a migration is allowed. It replaces the issue's "one
  command, no migration".

## Next

- F141.1 (migration), F141.3 and F141.5 (`supervise.rs`) touch protected paths
  of `bureau42.toml`, so their pull requests merge only on the owner's word.
- If another feature takes migration number 0039 first, F141.1 uses the next
  free one.
- The acceptance demo's scenarios that freeze or kill `b42d` under `b42 up`
  cannot run as plain tests; the Accept step has to drive `b42 supervise` with a
  fake `b42d` or call the observer pass.
