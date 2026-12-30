# Test handoff, feature 199, story install

## State

- Added 21 tests in `crates/b42/tests/install.rs`. All 21 fail: `todo!()`, no
  `install` subcommand, no `by_hand` mark or no README text. The other 200
  tests of `b42` pass. No crate depends on `b42`.
- Stubs: `crates/b42/src/install.rs` (new: `install`) and `pub mod install;`
  in `crates/b42/src/lib.rs`.
- There is no Docker here. Without the test database's container each test runs
  again with a stand-in `docker` that uses the host's `psql`, `pg_dump` and
  `pg_restore`. So the tests run in full here. With the container they use it;
  that way has not been run.
- Against a throwaway implementation, not committed, the 20 tests other than
  the README one passed (about 65 s).
- Demo: "A hand install of a bad build goes back" is
  `a_hand_install_of_a_bad_build_goes_back` and
  `the_command_of_a_bad_build_fails_and_says_why`. "Going back after a
  migration loses no work" is `going_back_after_a_migration_loses_no_work`.
  "A blocked deploy is installed by hand" needs the blocked rehearsal (story
  `deploy-rehearses`); the install half is
  `a_good_install_goes_live_with_a_backup_taken_after_the_stop`.

## Assumptions

- ASSUMPTION: the API is `b42::install::install(&Settings, sha, &dyn Notifier)
  -> Result<State>`: `Done`, `RolledBack`, or `Failed` after a failed backup
  (all `Ok`). A held lock, a missing release and a rollback that fails too are
  `Err`, the last with "the rollback failed too", as a deploy says it.
- ASSUMPTION: `sha` is the full name of the release folder.
- ASSUMPTION: the error for a missing release names the short commit.
- ASSUMPTION: the mark is the JSON key `"by_hand": true` in `journal.json`. It
  is there from before the stop and stays when `deploy` finishes the install.
- ASSUMPTION: the hold and the journal are written before the stop, and the
  journal names the backup (`dump`) before `up` of the new release.
- ASSUMPTION: the backup is in `<home>/backups/` with the ending `.dump`.
- ASSUMPTION: an install ends as a row in `deploys` with the journal's `id`.
- ASSUMPTION: a dead deploy's row ends as `failed` (had not switched), `done`
  (new build beats) or `rolled_back` (had switched).
- ASSUMPTION: after ending a dead deploy or install, `install` goes on with its
  own; the journal's `prev` is then what ran after that ending.
- ASSUMPTION: the command's output holds "b42 up failed" when that was why it
  went back, as the deploy's log line does.
- ASSUMPTION: a bad build in the demo may be one whose `b42d` exits at once
  (function) or whose `up` fails (command, so it need not wait 2 minutes).
- ASSUMPTION: the command reads `B42_HOME`, `B42_DATABASE_URL`,
  `B42_DB_CONTAINER` and `B42_CONFIG` through `Settings::from_env`.
- ASSUMPTION: "a session of its own" is checked as: the release's `b42 down`
  is not in the caller's process group.

## Owner answers

none

## Next

- `go_live` today leaves a healthy `current == sha` running. An install of the
  running commit must still stop, back up and restart it
  (`the_running_commit_is_backed_up_and_restarted`).
- A `by_hand` journal in `switching` with `current` old must back up before it
  switches, also when `b42 deploy` finishes it. Today's `go_live` does not.
- README: the test looks for `b42 install` between `### Deploy` and the next
  `###` or `##` heading.
- `rehearsal::remove` calls `docker`; the stand-in answers `ps` with nothing.
  `install` must not need another `docker` command than `exec`, `ps` and `rm`,
  or the tests fail where Docker is missing.
