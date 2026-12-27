# Fix #196: `b42 up` takes a plain shell for a running daemon

## State

- `b42 up` now asks herdr again when `pane process-info` cannot be read: 25
  times with 200 ms pauses, about 5 s plus the calls
  (`pane_runs_asked_again`, `crates/b42-herdr/src/panes.rs`).
- If herdr still cannot say about the `daemon` pane, `up` types the daemon
  command. The daemon lock keeps a second daemon from running.
- If herdr still cannot say about the old `b42d` pane, `up` starts nothing, as
  before.
- A rollback clears `dump` in the journal once the database is back. A resumed
  rollback then does not restore again (`crates/b42/src/deploy.rs`). The dump
  file stays in `backups/`.
- ADR-0022's table of crash points has a row for this.
- `cargo nextest run --workspace --profile ci`: 1098 passed, 1 failed, 1
  skipped. The failure, `f141 the_observer_shows_that_it_is_alive`, showed
  wall-clock times 4 minutes apart for lines 60 s apart (`ASSUMPTION`: the
  host clock jumped). It passed when run alone.
- `cargo clippy --workspace --all-targets` and `cargo fmt --check` pass.
- Expected 3 has no test. The deploy tests need Docker, which is not here, so
  they skip and pass: the rollback change was not run.

## Assumptions

- ASSUMPTION: a herdr that just started answers `process-info` within 5 s.
- ASSUMPTION: the one failed test came from a jump of the host clock, not from
  this change.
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
- A resumed rollback still stops the daemon and switches `current` to `prev`,
  and the hold stays set until it succeeds.
- Not changed, same race: `restart_strip` and the board panes
  (`crates/b42-herdr/src/layout.rs`) type nothing when herdr cannot say, so
  after a restart they can stay plain shells until the next `b42 up`.
