# Build first-rule of #188: handoff

## State

- `crates/b42-store/migrations/0045_bug_first.sql` adds `bug_first`
  (`bug_id`, `chosen_at`). A unique index on `(true)` keeps it to one row;
  the row is deleted with its bug.
- `crates/b42-store/src/first.rs` has `choose`, `read`, `delete`, `holds`,
  `waits_for` and the words of `Wait`. No stub is left.
- `cargo nextest run --workspace --profile ci`: 1183 passed, 1 skipped.
  `cargo clippy -p b42-store --all-targets -- -D warnings` is clean.
- Nothing calls `first` yet. No test was changed.

## Assumptions

- ASSUMPTION: the words of the waits that arc42 05 does not quote (deploy,
  usage limit, window, CI, other bug, not judged) are mine.
- ASSUMPTION: the next step is reproduce for `recorded` and fix for any other
  state.
- ASSUMPTION: any error of `usage::guard`, a database error too, is the wait
  `Unjudged`. Errors of the other reads are returned as `Err`.
- ASSUMPTION: a `running` run counts however old it is, for the refusal,
  `holds` and the wait for another bug. `usage::guard` ignores runs older
  than `IN_FLIGHT_MINUTES`.
- ASSUMPTION: `choose` does not lock the bug's row. A state change made
  without the plan window's lock can land between its check and its commit;
  `holds` then reads the new state.
- ASSUMPTION: `waits_for` reads in several steps, not one snapshot, so its
  answer is as of about now.

## Owner answers

none

## Next

- The runner can call `holds`, `read` and `delete` with its reservation
  transaction.
- `waits_for` takes the plan window's lock for a moment. Do not call it from
  a transaction that already holds that lock: it would block itself.
