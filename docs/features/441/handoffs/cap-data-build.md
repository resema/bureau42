# #441 cap-data: Build

## State

- `Policy` reads `bug_cap`: 2 when absent, refused below 1 or when not a
  whole number. It is read with `Policy::bug_cap()`.
- Migration `0066_bug_slots.sql` adds `repos.bug_cap` (`bigint`, 2) and
  `step_runs.bug_slot` (false), both not null.
- `b42_store::slots` has `set_cap`, `cap`, `taken` and `free`, each on the
  `PgConnection` the caller gives.
- Nothing calls `slots` or `bug_cap()` yet, and no run sets `bug_slot`.

## Assumptions

- ASSUMPTION: the key `bug_cap` and its default 2 (from the story spec).
- ASSUMPTION: 0066 is still the next free number when this merges.
- ASSUMPTION: no database check on `repos.bug_cap`; `Policy` refuses values
  below 1.

## Owner answers

none

## Next

- `slots::free` locks nothing. The runner story has to keep two callers from
  taking the last slot at once, on the transaction that records the run.
- `cap` and `free` return an error for a repository id that does not exist;
  `taken` returns 0 for it.
- The shared `CARGO_HOME` of the Build run was read-only, so the local tests
  used a scratch one under `/tmp`.
