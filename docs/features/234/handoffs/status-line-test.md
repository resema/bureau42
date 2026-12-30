# Handoff: story `status-line` of feature #234, Test

## State

- Added `crates/b42/tests/status_pause.rs` with four tests of
  `b42 status --line` through the built binary (SYS-175):
  - paused: since when and why after the daemon, stale and fresh;
  - without a note: `no note`;
  - long note: 40 characters shown whole, longer ones cut;
  - after `resume`: the old line again.
- No stubs and no other code changed.
- Run with `-p b42 --test status_pause --test status`: the four new tests
  fail because the line shows no pause; the five in `status.rs` pass.
- The old line without any pause is already covered by the tests in
  `crates/b42/tests/status.rs`.

## Assumptions

- ASSUMPTION: the pause is its own part between ` · ` separators:
  `daemon ● · paused since <time>: <note> · 0 need you · …`.
- ASSUMPTION: "cut at 40 characters" counts characters, not bytes, and the 40
  include a closing `…`: a longer note shows its first 39 characters and `…`.
  A note of exactly 40 is shown whole. This is how the board's `clip` cuts.
- ASSUMPTION: the host's time zone is the one `heartbeat::local_zone` gives,
  so `TZ` decides it. The tests set `TZ=Asia/Tokyo`.

## Owner answers

none

## Next

- `b42_store::pause::current` already gives `since` in the host's time zone,
  and `reason()` gives the note or `no note`.
- `b42_board::render::clip(note, 40)` is public, `b42` already depends on
  `b42-board`, and it cuts as the tests expect.
- The line must stay `bureau42 ?` when the database cannot be read
  (`status.rs` tests).
