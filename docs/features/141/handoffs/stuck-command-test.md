# Handoff: Test of stuck-command #141

## State

- Added `crates/b42/tests/stuck.rs`: 23 tests of the built `b42 stuck` and of
  `b42::stuck::look`, among them demo scenarios 1 to 5 (`scenario_*`).
- Stubs: `crates/b42/src/stuck.rs` (new: `Kind`, `Stuck`, `Look`, `look` with
  `todo!()`) and `crates/b42/src/lib.rs` (`pub mod stuck;`). No stub in
  `main.rs` or `refs.rs`.
- All 23 fail: on `not yet implemented` or on the unknown subcommand `stuck`.
  The other 85 tests of `b42` pass; `cargo clippy -p b42 --all-targets` is
  clean. The other crates were not run.
- SQL that a test runs after its first call of the missing code has not run
  yet.

## Assumptions

- ASSUMPTION: `look` takes `&mut PgConnection` and returns `Result<Look>`.
  `Look` has `at`, `stuck` and `deploy_excuses`.
- ASSUMPTION: `at` and `Stuck::since` are the database's text of a
  `timestamptz`, exact, since `sqlx` has no time type here and a manifest may
  not change. The tests cast them back with `$1::timestamptz`.
- ASSUMPTION: the daemon's key and reference are both `daemon`, and its line
  with a heartbeat contains `daemon`.
- ASSUMPTION: `Stuck::line` is exactly the printed line, without the newline.
- ASSUMPTION: the command prints only the lines of the stuck things on
  standard output, one each.
- ASSUMPTION: `deploy_excuses` is true while a hold of at most 60 minutes
  excuses a silent daemon. Its value with a fresh heartbeat is not tested.
- ASSUMPTION: a queue entry that no bug, feature or story holds is named with
  at least the repository's name and the pull request's number. The entry of an
  accept pull request is not tested.
- ASSUMPTION: the two tests of the 10 second limit allow 14 seconds for the
  whole process.
- ASSUMPTION: `security` is run through `PATH`, as `keychain.rs` does now; the
  tests put a script of their own in front of it.

## Owner answers

- The owner's note on this retry: the earlier failure was a wrong test on
  `main` (#146), not these tests. Nothing else was used.

## Next

- Implement `look` and add `Command::Stuck` in `main.rs`. The command exits 0
  or 1, never through the `b42:` error path on standard error.
- The 10 seconds cover `database_options()` too, which blocks on `security`:
  run it off the async thread, and end the process without waiting for it.
- The queue entry's reference goes into `refs.rs`; bugs, features and stories
  hold a pull request by `pr_number` (and `accepts` does too).
- An item's reference is `refs::of_item`.
- Kind `stuck` is left out of the items. The test drops the kind's check
  constraint itself, so it needs no migration.
