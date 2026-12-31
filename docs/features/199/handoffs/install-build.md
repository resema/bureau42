# Build handoff, feature 199, story install

## State

- `b42 install <sha>` is built: `b42::install::install` and the command, which
  runs in a session of its own, as `b42 deploy` does.
- `b42 deploy` and `b42 install` finish what a dead install left, as ADR-0059
  "Crash points" says. `install` ends a dead deploy as "An unfinished deploy"
  says.
- The journal in the file has `"by_hand": true` for an install. `Journal` has
  no new field.
- `deploy.rs`: the worker start, the health check and the switch are functions
  that both commands use. A plain deploy behaves as before.
- README (Deploy) documents the command.
- CI failed once: `a_release_that_is_not_built_is_refused_and_nothing_stops`
  could not create its database, because `template1` was in use for 5 s.
  `restore_live` in `deploy.rs` no longer stays connected to `template1` while
  the backup restores. This also changes a deploy's rollback.
- Here `cargo nextest run -p b42 --profile ci` passed (221 tests), and clippy
  for `b42` and fmt were clean. No crate depends on `b42`. The tests ran
  without the database's container, so with the stand-in `docker`.

## Assumptions

- ASSUMPTION: the connection that held `template1` in the failed CI run was the
  one of `restore_live`, in a test running at the same time. It is the only one
  in the code that stays open for long. The CI log names no holder, and the
  failure was not reproduced here.
- ASSUMPTION: a dead install is told from its journal like this. `switching`
  with `current` not at `sha`, or with no backup recorded, starts again from
  the stop. The second case covers an install of the running commit.
- ASSUMPTION: a backup counts, and is recorded in the journal, only after its
  restore worked.
- ASSUMPTION: a failed stop is handled like a failed backup: the old release
  starts and the hold is lifted.
- ASSUMPTION: a failed backup raises an Inbox exception too, so that one that
  `b42 deploy` meets while finishing an install is not silent.
- ASSUMPTION: when the old release does not start after a failed backup, the
  hold and the journal stay, and the next run starts again from the stop.
- ASSUMPTION: a leftover rehearsal that cannot be removed refuses the install.
- ASSUMPTION: after ending a dead deploy or install, `install` goes on with its
  own, also for the same commit. Pruning while it ends the dead one keeps the
  release that is to be installed.
- ASSUMPTION: the Inbox title of an install is "Install of `<sha>` failed".
- ASSUMPTION: the `migrates` column of an install's `deploys` row stays false.
  A rollback compares the migrations itself.

## Owner answers

none

## Next

- A release from before this change ignores `by_hand`. If an install dies while
  `current` still points at such a release, its `b42 deploy` switches without a
  backup. Run `b42 install` again with the `b42` that started it instead.
- The order is hold, then journal, as ADR-0059 says. A run that dies between
  the two leaves a hold with no journal; the next install or deploy that
  reaches its end lifts it.
