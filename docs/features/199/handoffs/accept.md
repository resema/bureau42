# Accept handoff, feature 199

## State

- `crates/b42-acceptance/tests/f199.rs` has one test per scenario of the demo.
  All 9 pass here (two runs, about 11 s each), with `cargo build -p b42` and
  then `cargo nextest run -p b42-acceptance --test f199 --profile ci`.
  `clippy -D warnings` on the file is clean. CI has not run it.
- Each test runs the built `b42` (`deploy B`, `install B`, or the command of
  the Inbox item) on a live database of its own and two test builds.
- Scenarios and tests:
  - A good build is rehearsed, then goes live:
    `a_good_build_is_rehearsed_then_goes_live`
  - A build with a migration passes the rehearsal:
    `a_build_with_a_migration_passes_the_rehearsal`
  - A build that starts no daemon never reaches live:
    `a_build_that_starts_no_daemon_never_reaches_live`
  - A rollback that cannot work never reaches live:
    `a_rollback_that_cannot_work_never_reaches_live`
  - The rehearsal acts on nothing: `the_rehearsal_acts_on_nothing`
  - No known password opens the copy: `no_known_password_opens_the_copy`
  - A blocked deploy is installed by hand:
    `a_blocked_deploy_is_installed_by_hand`
  - A hand install of a bad build goes back:
    `a_hand_install_of_a_bad_build_goes_back`
  - Going back after a migration loses no work:
    `going_back_after_a_migration_loses_no_work`
- Stood in for, so not proven by these tests:
  - Docker: a script makes each "container" a local Postgres cluster.
  - herdr: a script; a server and its panes are plain processes. No real herdr
    restart is tried, so a fault like #196 would not show.
  - Builds A and B: their `up`, `down`, `migrate` and `b42d` are scripts. The
    real `b42 up` and `b42 down` do not run.
  - `gh` and `claude`: scripts that record each call.

## Assumptions

- ASSUMPTION: "starts no daemon" and "never beats" mean that `up` of B fails.
  A build whose `up` succeeds without a daemon is not tested: `b42` then waits
  2 minutes for a heartbeat, and CI ends a test after 60 s.
- ASSUMPTION: a migration is a new row in `_sqlx_migrations` with a new table,
  and a build without it refuses to start on a database that has it.
- ASSUMPTION: CI's runner has the Postgres server programs under
  `/usr/lib/postgresql/<version>/bin`, as GitHub's Ubuntu images do (version
  16 there, 17 here). The tests use them also where Docker is there.
- ASSUMPTION: the tests run on Linux only (`/proc`, `flock`, `setsid`,
  `shuf`). They fail on a Mac.
- ASSUMPTION: a refused login with the stand-in shows that bureau42 gives the
  copy a password of its own, since the stand-in uses the one it is given.
- ASSUMPTION: "no GitHub write and no agent run" is shown by test daemons that
  try `gh`, `git push`, `claude` and `docker rm` in the rehearsal and are
  refused each time.
- ASSUMPTION: "no step or merge started while B ran" is shown by B asking, as
  it runs, with `b42 step run` and `b42 queue run`.
- ASSUMPTION: "A's heartbeat never pauses" means the same daemon process, no
  stop of the live herdr, and no gap of 5 s or more.

## Owner answers

- The note on the second try (by Claude for the owner, 2026-12-31): the step
  budget is now 8,000,000 tokens. It changes nothing in the tests.

## Next

- No scenario is red, and there is no question for the owner.
- What only real Docker and real herdr can show is still open. A first real
  `b42 deploy` after this feature is live is the check for it.
- With `-p b42-acceptance`, run `cargo build -p b42` first; `--workspace`
  builds it by itself.
