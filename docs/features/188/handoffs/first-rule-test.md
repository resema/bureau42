# Test first-rule of #188: handoff

## State

- 30 tests in `crates/b42-store/tests/first.rs` and the changed
  `sys12_migrations_create_all_tables` (`tests/schema.rs`, now lists
  `bug_first`) fail. The other 54 `b42-store` tests pass.
- Stubs: `crates/b42-store/src/first.rs` (new; every body is `todo!()`) and
  one line `pub mod first;` in `crates/b42-store/src/lib.rs`.
- No migration is added.
- With a throwaway implementation and migration `0045`, all 85 `b42-store`
  tests passed; both were removed again. Only `b42-store` was run, not the
  whole workspace.
- The feature demo "a finished bug is refused" is covered at the store by
  `f188_a_finished_bug_is_refused_as_done`. The other demo scenarios need
  later stories.

## Assumptions

- ASSUMPTION: the API is that of the stub: `choose(pool, issue, repo)`;
  `read`, `delete` and `holds` take any executor, so the runner can call them
  in its reservation transaction; `waits_for(pool, window_pu)` gives
  `Option<Wait>`, `None` meaning nothing to wait for.
- ASSUMPTION: `--repo` is matched against the repository's name, and
  `First::repo` holds that name.
- ASSUMPTION: only two waits have exact words (the two quoted in arc42 05).
  For the others the tests ask only that `Display` contains `deploy`,
  `plan window`, `CI`, the reset time or the error. A window wait with no
  reset time contains no digit.
- ASSUMPTION: a refusal names the state (`fixing`, `done`, ...) or says
  `running`; for a dropped bug `exception` or `dropped` will do; a number in
  two repositories names both.
- ASSUMPTION: a reading older than `START_READING_MINUTES` is no current
  reading, as `usage::guard` refuses on it.
- ASSUMPTION: a database error may be an `Err` or a wait; it is never
  `Ok(None)`.
- ASSUMPTION: the tests run under nextest (one process each). The test of an
  invalid settings file sets that file for its whole process.

## Owner answers

none

## Next

- Add the migration with the next free number (`0045` now). The test wants
  at most one row, `chosen_at` kept when the same bug is chosen again, and
  the row gone with its bug.
- `choose` must take `hold::lock` before it judges the bug: a test holds the
  lock, records a run, and expects the refusal.
- `usage::guard` takes the same lock in its transaction, so `waits_for` must
  not hold it while it needs a second connection (test pools have two).
