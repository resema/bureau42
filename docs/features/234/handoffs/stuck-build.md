# Handoff: story `stuck` of feature #234, Build

## State

- `look` in `crates/b42/src/stuck.rs` leaves out a `queued` entry that waits
  for no open item, while paused and until 30 minutes after the last resume.
  The 30 minutes since `updated_at` still apply.
- The look asks with `to_regclass` whether `pauses` exists. It runs no
  migration and reads as without a pause when the table is missing.
- `cargo nextest run -p b42 --profile ci`: 221 passed, the 8 tests of
  `stuck_pause` among them. No other crate depends on `b42`.
- `cargo fmt --check` and `cargo clippy -p b42 --all-targets -- -D warnings`
  are clean.

## Assumptions

- ASSUMPTION: an entry whose asked item is answered waits for no open item,
  like one that never asked.
- ASSUMPTION: a held entry listed again after a resume keeps `updated_at` as
  its `since`, on its line and in the look. Only the limit counts from the
  resume.

## Owner answers

none

## Next

- A held entry's line can say "unchanged since" a time long before the last
  resume.
