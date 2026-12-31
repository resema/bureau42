# Handoff: Build of story `queue`, feature #234

## State

- `claim` in `crates/b42-queue/src/engine.rs` puts nothing in flight while a
  pause is open. It asks `b42_store::pause::current` in the claim's
  transaction, after `b42_store::hold::lock`, beside the deploy hold.
- No other code changed. No test file changed.
- `cargo nextest run -p b42-queue -p b42 -p b42-wire -p b42d
  -p b42-acceptance --profile ci`: 409 passed, 0 skipped. The five tests of
  `tests/pause.rs` are among them.
- `cargo fmt --check` and `cargo clippy -p b42-queue --all-targets -- -D
  warnings` are clean.

## Assumptions

- ASSUMPTION: a claim held by a pause ends the run like one held by a deploy:
  the run succeeds and its report does not mention the pause.
- ASSUMPTION: recovery still runs while paused. It reads GitHub, records
  entries merged or closed there, and requeues the rest.
- ASSUMPTION: an entry claimed before the pause runs to its end, including
  branch updates, migration renumbering, waiting for checks and the merge.
- ASSUMPTION: the table `pauses` exists wherever the queue runs. `claim` errors
  on a database without migration `0053_pauses.sql`.

## Owner answers

none

## Next

- A queue run during a pause says nothing about the pause. Showing it is left
  to the stories that own the status line and the board.
