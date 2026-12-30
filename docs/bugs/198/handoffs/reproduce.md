# Reproduce #198: tests leave their fake daemon running

## State

- Added three failing tests. No product code and no test cleanup changed.
  - `bug198_a_failed_supervise_test_leaves_no_fake_daemon`
    (`crates/b42/tests/supervise.rs`): the test panics, `Pane::drop` kills
    only `b42 supervise`, and the fake `b42d` stays.
  - `bug198_an_observer_pane_leaves_no_fake_daemon`
    (`crates/b42/tests/observer_supervise.rs`): `Pane::drop` sends SIGTERM,
    waits 2 s, then SIGKILL. A `b42d` that ignores SIGTERM stays.
  - `bug198_a_deploy_test_that_ends_early_leaves_no_daemon`
    (`crates/b42/tests/deploy.rs`): the world is dropped without
    `World::done`, and the `nohup` daemon stays.
- The shared check is `crates/b42/tests/common/mod.rs`. It reads `ps`, waits
  up to 5 s, kills what is left and then fails.
- Full run after `b42-postgres` with `cargo nextest run --workspace --profile
  ci`: 1101 tests, 1098 passed, these 3 failed, 1 skipped. It took 662 s.
- `cargo clippy -p b42 --tests` and `cargo fmt --all --check` are clean.
- **The issue's cause does not match what was observed.** The leftover is most
  likely from `deploy.rs`, not from the `supervise` tests:
  - `b42_deploy_e2e_40629` is the database name `World::new("e2e", ..)` makes
    in `sys64_deploy_goes_live_or_goes_back`.
  - Its `HEALTHY` `b42d` calls `psql` every 0.3 s. The `supervise` fakes call
    no database.
  - The path `home/current/b42d` is how `deploy.rs` lays out and starts its
    daemon. The `supervise` tests have no `home/` folder, and their daemon
    shows as `releases/abc/b42d`.
- The leak in the `supervise` tests that the issue describes is real too.
- There is no Docker here. The new deploy test does not need the container;
  the older container tests in `deploy.rs` return early, so their PASS here
  proves nothing.

## Assumptions

- ASSUMPTION: the deploy tests are part of this bug, although "Expected" names
  only tests that start `b42 supervise`. The observed process points there.
- ASSUMPTION: the deploy run ended without `World::done`, by a panic or an
  interrupt. Which one is not known.
- ASSUMPTION: matching `<B42_HOME>/` in the command line finds every process
  that matters. A child whose command line lacks it, such as `sleep`, is not
  seen.
- ASSUMPTION: `ps -A -ww -o pid=,args=` works on macOS as on Linux. It was run
  on Linux only.
- ASSUMPTION: the new tests show cleanup on a panic or an early drop. A test
  process that is killed runs no `Drop`, and no test here covers that.

## Owner answers

none

## Next

- Fix the cleanup in all three files. For example, end every process under the
  temporary home on drop, or use a process group.
- `deploy.rs`: `World` has no `Drop`. The fix needs one.
- `supervise.rs`: two tests hold a bare `Child` with no guard
  (`sys65_a_crash_is_restarted_and_a_clean_end_is_not` and
  `sys65_a_signal_reaches_the_daemon_and_nothing_starts_again`). The new test
  only exercises `Pane`, so guard these too.
- Expected 2 (every such test fails on a leftover) needs the fix to call
  `common::assert_none_left` from each cleanup, without a second panic while
  a test is already unwinding.
- Not tested: `crates/b42-acceptance/tests/f141.rs` cleans up through `/proc`,
  which macOS does not have, so it probably does nothing there.
- An interrupted run needs more than `Drop`. The issue's "shift left" check
  after the local test run would cover it. It was not built here.
- Owner: the issue text blames the `supervise` tests. Please note the
  `deploy.rs` finding above.
