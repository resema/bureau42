# Fix #196: `b42 up` takes a plain shell for a running daemon

## State

The owner's note on #206 asked for three things. All three are done.

1. A herdr that does not answer for a pane.
   - What happened on 2026-12-27: for more than 8 minutes `pane list` showed
     the restored panes, and every call on them answered `pane_not_found`.
   - `b42 up` asks `pane process-info` again, 25 times with 200 ms pauses
     (`panes::holds`). `Herdr::with_asks` sets other values in tests.
   - If herdr still cannot say, `up` fails. The message names the pane and
     herdr's error, and gives the command to start the supervisor by hand. It
     types nothing. This holds for the `daemon` pane and for the old `b42d`
     pane.
   - `up` does not start the supervisor outside herdr by itself. `b42 down`
     only stops herdr, so it could not stop such a supervisor, and a deploy
     would then fail with "the daemon did not stop".
2. Typing only into a plain shell.
   - Every place that starts a restored pane again uses `panes::needs_start`:
     the daemon pane, the board, plan and data panes, the strip, the run panes
     and the feature workspace.
   - A plain shell means: every foreground process is `sh`, with no argument
     but `-i` or `-l`. A script, `sh -c` or Claude Code with a shell child is
     not one.
   - If the `daemon` pane runs something else, `up` fails and says what runs.
   - If herdr cannot say, nothing is typed.
3. A failed rollback.
   - A rollback clears `dump` in the journal once the database is back. A
     resumed rollback then does not restore again
     (`crates/b42/src/deploy.rs`). The dump file stays in `backups/`.
   - ADR-0022's table of crash points has a row for this.

Tests: `sys33_bug196_*` and `sys29_bug196_*` in
`crates/b42-herdr/tests/daemon_pane.rs`, and
`sys64_bug196_a_failed_rollback_does_not_restore_the_dump_again` in
`crates/b42/tests/deploy.rs`. The new ones fail on the code of `main`. The
deploy tests ran with the test database's container.

## Assumptions

- ASSUMPTION: a herdr that just started answers `process-info` within 5 s,
  unless it is in the lasting failure above.
- ASSUMPTION: the panes' shell is `sh`, as bureau42's herdr config sets it. A
  config with another `default_shell` gets no restarts, and `up` fails for the
  daemon pane.
- ASSUMPTION: the real herdr gives the pane's shell as `sh` with no other
  arguments. No real herdr was run.
- ASSUMPTION: keeping the database as it is on a resumed rollback is right even
  if a newer build migrated it since. The old build may then not start, and
  putting the dump back is a manual step.

## Owner answers

- 2026-12-27: "The failed rollback should not restore the dump again."

## Next

- Why herdr loses its restored panes is not known. While it does, a deploy and
  its rollback both fail, now with the cause in the deploy log, and bureau42
  stays down until the supervisor is started by hand.
- A rehearsal with a real herdr restart is #199.
- A resumed rollback still stops the daemon and switches `current` to `prev`,
  and the hold stays set until it succeeds.
