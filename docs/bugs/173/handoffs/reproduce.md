# Handoff: reproduce #173

## State

- Added two tests in `crates/b42-queue/tests/migrations.rs`. The bug is not
  fixed; no product code changed.
- `bug173_the_later_migration_with_a_taken_number_gets_the_next_free_one`
  fails: the second pull request merges as `0040_usage_limit.sql`, expected
  `0041_usage_limit.sql`.
- `bug173_an_approval_survives_a_new_number_but_not_new_sql` fails: after a
  new number with the same content, the queue asks again. It reports
  (merged, failed, asked) = (0, 0, 2), expected (1, 0, 1).
- Full workspace run: 1028 tests, 1026 passed, these 2 failed, 1 skipped.
- Cause in the code: `crates/b42-queue/src/engine.rs` never compares a new
  migration with those on main. The approval fingerprint in
  `crates/b42-queue/src/protect.rs` is made of "path blob", so a new file
  name is a new fingerprint.
- A lower number after a higher one: sqlx 0.8.6 `Migrator::run` applies
  every migration that is not applied yet, whatever its number. This is from
  reading its source; no test was added.

## Assumptions

- ASSUMPTION: the merge queue does the renumbering, since the issue says it
  notices the clash before it merges.
- ASSUMPTION: migrations are the files `crates/*/migrations/NNNN_name.sql`,
  and the next free number is main's highest plus one, four digits wide.
- ASSUMPTION: a renumbering shows in `FakeForge` as a changed path in the
  pull request's `files`. The fake has no list of main's files yet; the fix
  has to make it know what was merged.
- ASSUMPTION: an approval also stays valid when the number was changed by
  hand, not only by bureau42. The second test renames by hand.
- ASSUMPTION: one queue run renumbers, checks and merges. The first test
  expects both pull requests merged after one run.

## Owner answers

none

## Next

- Not covered by a test: "also where the branch names the file". The queue's
  forge can't read or change a branch's file list beyond `diff`, so the fix
  needs a new operation and its own test for references to the old name.
- The first test only asserts that a check was asked for the final head. It
  does not prove that the merge waits for checks on a renumbered head.
- Not covered: keeping a migration that is on main unchanged. The fix should
  test that only files the pull request adds are renamed.
- `crates/b42-queue/**` is a protected path, so merging these tests asks the
  owner.
