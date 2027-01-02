# Handoff: story cap-data, Test step (#441)

## State

- Wrote 13 tests, all named `sys221_*`. All fail now: on a `todo!()` stub, on
  a missing column, or because a bad `bug_cap` is still accepted.
  - `crates/b42-bug/tests/repo_policy.rs`: 3 tests (default 2, value read,
    refused values).
  - `crates/b42-store/tests/schema.rs`: 2 tests (`repos.bug_cap` is 2,
    `step_runs.bug_slot` is false, neither takes null).
  - `crates/b42-store/tests/slots.rs` (new): 8 tests (stored cap, count, what
    does not count, free slot, the caller's transaction).
- Added stubs in:
  - `crates/b42-bug/src/policy.rs`: the method `Policy::bug_cap`.
  - `crates/b42-store/src/slots.rs` (new): `set_cap`, `cap`, `taken`, `free`.
  - `crates/b42-store/src/lib.rs`: `pub mod slots;`.
- No migration was written.
- Ran `b42-store`, `b42-bug` and the crates that depend on them: only the 13
  new tests fail.
- No scenario of the acceptance demo can pass with this story alone (they need
  the later run and lane stories), so no acceptance test was written.

## Assumptions

- ASSUMPTION: the key `bug_cap` and its default 2, as the story marks them.
- ASSUMPTION: the API is `Policy::bug_cap(&self) -> usize` and, in `slots`,
  `set_cap(conn, repo_id, cap)`, `cap(conn, repo_id)`, `taken(conn, repo_id)`
  and `free(conn, repo_id)`, with `conn: &mut PgConnection`, `repo_id: i64`
  and caps and counts as `usize`. A method, not a field, because a stub cannot
  add the field's initializer.
- ASSUMPTION: both new columns are `not null`.
- ASSUMPTION: "of bugs of that repository" is through `step_runs.bug_id`, so a
  row without a bug never counts.
- ASSUMPTION: a free slot means `taken < cap`, also after the cap was lowered
  below the number taken.

## Owner answers

none

## Next

- The next free migration number in this clone is 0066.
- `Policy::bug_cap` may return a new field filled in `from_toml` like
  `story_cap`, with the same "at least 1" check.
- The stubs' unused-variable warnings go away once the bodies exist.
