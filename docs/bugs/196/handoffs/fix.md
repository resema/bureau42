# Fix #196: `b42 up` takes a plain shell for a running daemon

## State

- `b42 up` asks herdr again when `pane process-info` cannot be read: 25 times
  with 200 ms pauses, about 5 s plus the calls (`pane_runs_asked_again`,
  `crates/b42-herdr/src/panes.rs`).
- If herdr still cannot say about the `daemon` pane, `up` types the daemon
  command. The daemon lock keeps a second daemon from running.
- If herdr still cannot say about the old `b42d` pane, `up` starts nothing, as
  before.
- A rollback clears `dump` in the journal once the database is back. A resumed
  rollback then does not restore again (`crates/b42/src/deploy.rs`). The dump
  file stays in `backups/`.
- ADR-0022's table of crash points has a row for this.
- An earlier attempt at this step ran longer than 1200 s. The code was already
  committed, so this attempt checked it again and changed only this handoff.
- `cargo nextest run --workspace --profile ci`: 1126 passed, 1 skipped, none
  failed. It includes the test that the step named as failing. The build took
  84 s and the tests 660 s, without the crate download.
- 16 tests ran longer than 60 s, those reported as slow being in
  `b42-acceptance::f141` and `b42::observer_supervise`.
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` pass.
- Expected 3 has no test. Docker is not here, so the deploy tests that need it
  skip and pass: the rollback change was not run.

## Assumptions

- ASSUMPTION: a herdr that just started answers `process-info` within 5 s.
- ASSUMPTION: the 1200 s overrun came from the length of the whole suite plus
  the build, on a slower or busier machine. No test hung in this run.
- ASSUMPTION: when herdr never answers, starting the daemon is better than
  leaving a plain shell. If a daemon does run there, the typed line waits in
  the terminal and the shell may run it after that daemon ends.
- ASSUMPTION: keeping the database as it is on a resumed rollback is right even
  if a newer build migrated it since. The old build may then not start, and
  putting the dump back is a manual step.

## Owner answers

none

## Next

- Check in CI that `sys64_a_deploy_that_died_is_finished_or_undone` passes with
  Docker.
- The test command leaves little room under a 1200 s step limit. If the step
  overruns again, raise the limit or shorten the slow tests.
- A resumed rollback still stops the daemon and switches `current` to `prev`,
  and the hold stays set until it succeeds.
- Not changed, same race: `restart_strip` and the board panes
  (`crates/b42-herdr/src/layout.rs`) type nothing when herdr cannot say, so
  after a restart they can stay plain shells until the next `b42 up`.
