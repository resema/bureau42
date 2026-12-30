# Reproduce #196: `b42 up` takes a plain shell for a running daemon

## State

- One failing test, in `crates/b42-herdr/tests/daemon_pane.rs`:
  `sys33_bug196_up_starts_the_daemon_when_herdr_cannot_say_at_first_after_a_restart`.
- Its fake herdr fails the first two `pane process-info` calls for the
  `daemon` pane (exit 1) and then answers `/bin/sh`.
- It fails for the reason in the issue: `up_in` types no `pane run` at all.
- `cargo nextest run -p b42-herdr --profile ci`: 93 tests, 92 passed, only
  the new one failed.
- `cargo fmt --all --check` and `cargo clippy -p b42-herdr --tests` pass.
- The whole workspace suite was not run. The previous attempt at this step
  was rejected for running longer than 1200 s.
- Expected 1 is covered by the new test.
- Expected 2 (daemon lock) got no new test: the issue reports no second
  daemon.
- "Keep" is covered by the existing test
  `sys33_up_restarts_the_daemon_in_its_pane_when_a_herdr_restart_left_a_plain_shell`
  (second half).
- Expected 3 (rollback) has **no test**. There is no `docker` here, so the
  tests in `crates/b42/tests/deploy.rs` that need the database container
  skip and pass.
- No product code changed.

## Assumptions

- ASSUMPTION: a failing `pane process-info` of the real herdr ends the command
  with a non-zero exit. The server log in the issue only says
  `outcome="error"`.
- ASSUMPTION: two failed calls are within the "short while" of Expected 1. A
  fix that gives up after fewer than three calls does not pass the test.
- ASSUMPTION: when herdr never answers, what `up` should do is left to the
  fix. The test does not pin it.

## Owner answers

none

## Next

- The fix: `pane_runs` (`crates/b42-herdr/src/panes.rs:811-818`) is also used
  for the old `b42d` pane (`crates/b42-herdr/src/instance.rs:361`). There,
  `true` on no answer is what prevents a second daemon.
- The issue and the code disagree on Expected 3. The issue says the resumed
  `roll_back` restores the dump again. `restore_live`
  (`crates/b42/src/deploy.rs:767-771`) returns without a restore when the live
  database's migrations equal those of the dump.
- From reading the code (not run): a second restore happens only if the live
  migrations differ from the dump's by then, or cannot be read. An example is
  a newer build that was started by hand and migrated.
- The resumed rollback still stops the daemon and switches `current` back to
  `prev`, whatever was done since the failed one.
- The owner or the fix step should decide what a failed rollback leaves
  behind. A test for it in `crates/b42/tests/deploy.rs` needs the database
  container.
