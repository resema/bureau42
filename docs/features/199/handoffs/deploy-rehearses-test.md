# Test handoff, feature 199, story deploy-rehearses

## State

- Changed the three listed tests in `crates/b42/tests/deploy.rs`, added 14
  tests there and one in `crates/b42/tests/install.rs`. No stubs, no
  production code.
- `cargo nextest run -p b42`: 248 run, 231 passed, 17 failed (the 17 above).
  Clippy on `b42` with tests is clean. No crate depends on `b42`.
- With a throwaway wiring (not committed) the 17 passed. So did the other
  tests of `deploy.rs` and `install.rs` that ran with them.
- There is no Docker and no herdr here. `deploy.rs` now runs without Docker:
  a fake `docker` makes each "container" with the local `initdb`. The real
  Docker way and the real herdr part have not been run.
- Demo to test (all in `deploy.rs`):
  - good build: `a_good_build_is_rehearsed_then_goes_live`
  - migration: `a_build_with_a_migration_passes_the_rehearsal_and_goes_live`
  - no daemon: `a_build_that_starts_no_daemon_never_reaches_live`
  - rollback: `a_rollback_that_cannot_work_never_reaches_live`
  - acts on nothing: `the_rehearsal_of_a_deploy_acts_on_nothing`
  - password: `no_known_password_opens_the_copy_a_deploy_rehearses_on` (the
    login from another container is already in `rehearsal.rs`)
  - by hand:
    `a_blocked_deploy_is_installed_by_hand_with_the_command_of_the_inbox_item`
  - the two hand-install scenarios are covered by `install.rs` already.
- No test for "no option skips it": it would pass today.

## Assumptions

- ASSUMPTION: the deploy finds `herdr` on its own `PATH` and hands its full
  path to `Rehearsal::new`. `Settings` gets no new field (the tests build it
  as a literal).
- ASSUMPTION: `Settings.env` is the `added` list of the rehearsal.
- ASSUMPTION: each heartbeat of the rehearsal waits `Settings.health_limit`.
- ASSUMPTION: the lines of `Rehearsal::run` go into the deploy's log
  unchanged (`rehearsal: <step>: passed`).
- ASSUMPTION: the journal and the row say `rehearsing`.
- ASSUMPTION: the Inbox body holds the step's name, the reason, the text
  "skips the rehearsal" (any case) and the last lines of the rehearsal's logs.
- ASSUMPTION: the command is one line, unquoted:
  `B42_HOME=<home> <home>/releases/<running sha>/b42 install <new sha>`. The
  test runs that part of the line with `sh -c`.
- ASSUMPTION: "the default home" is `$HOME/.local/share/bureau42`.
- ASSUMPTION: a leftover is removed also when the deploy then fails to find
  the commit.
- ASSUMPTION: the "real builds" test calls `Rehearsal::run` with the real
  `b42` and `b42d`, after a deploy of script builds. It skips that part without
  `herdr` on `PATH` or without `b42d` beside `b42`.

## Owner answers

none

## Next

- The migration is `crates/b42-store/migrations/0055_*rehears*.sql` or later.
  `touch crates/b42-store/src/lib.rs` if the build does not pick it up.
- `rehearsal::remove` needs a `Target` with a log path before the journal of
  the new deploy exists.
- Time: `sys64_deploy_goes_live_or_goes_back` took 47 s and
  `sys64_a_deploy_that_died_is_finished_or_undone` 39 s here with the throwaway
  wiring. The CI limit of the `deploy` tests is 120 s, and real containers may
  be slower than the fake ones.
- The fake releases use `psql` from `/usr/bin` or `/bin` in a rehearsal, with
  `B42_DATABASE_URL`, as `rehearsal_run.rs` does.
