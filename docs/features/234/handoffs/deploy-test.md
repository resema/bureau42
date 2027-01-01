# Handoff: story `deploy` of feature #234, Test

## State

- Stub, the only file outside the test paths:
  `crates/b42-store/src/pause.rs` has
  `carry_over(from: &mut PgConnection, to: &mut PgConnection) -> Result<()>`
  with `todo!()`.
- `crates/b42-store/tests/pause_carry.rs` (new), five tests: the pauses are
  replaced with ids and sequence, twice over; no pause leaves none; only the
  columns of `to` are copied; a table missing on either side is skipped; a
  failed copy is an error.
- `crates/b42/tests/deploy.rs`, three added tests: a deploy and then a rollback
  with a restore keep the pause (also the one made after the backup, and the
  hold is lifted); a failed copy fails the rollback and keeps the hold; a run
  that died between the renames copies again.
- "A deploy that goes live keeps who, since and note" passes today, so it is
  the first half of the rollback test and not a test of its own.
- All eight new tests fail. The other tests of the run passed (1606, 4
  skipped), for `b42-store` and every crate that depends on it.
- This container has no Docker, so there the tests in `deploy.rs` return early
  and pass. They were run with a temporary `docker` stand-in (outside the repo)
  against the local Postgres: the three new ones fail, the six others pass.
  The five tests of `pause_carry.rs` fail without it.
- No test has been run against an implementation.

## Assumptions

- ASSUMPTION: `carry_over` takes two open connections, so that the caller can
  close them before it renames a database.
- ASSUMPTION: "the id sequence included" means that `to` gives the same next id
  as `from`, not only one above the highest id.
- ASSUMPTION: the acceptance scenario "a deploy keeps the pause" through the
  wired daemon, with its ready story, belongs to the story `demo`.
- ASSUMPTION: "Deploy code writes the pause in no other place" needs no test of
  its own.

## Owner answers

none

## Next

- The tests of `pause_carry.rs` use two schemas of one database as `from` and
  `to`. So `carry_over` must read through each connection (no SQL across
  databases) and find the table and its columns by the connection's
  `search_path` (`to_regclass`), not by table name in all schemas.
- A failed copy must leave `<db>_restore` not renamed; the test then connects
  to it, so `carry_over`'s connections must not block that or the later rename.
