# Bug #208: reproduce handoff

## State

Three tests show the bug. All three fail on the current code. No product code
is changed.

- `crates/b42-agent-claude/tests/bug208.rs`: `parse` of a `/usage` result with
  the week line and no session line errors with "has no current session in the
  known form". It should give five_hour 0 % and keep the seven-day line.
- `crates/b42-runner/tests/bug208.rs`,
  `bug208_a_run_starts_when_the_new_window_has_no_session_yet`: with no valid
  reading and that same output, the run is refused. It should start and leave a
  0 % reading.
- Same file, `bug208_a_reading_of_minutes_ago_is_read_anew_before_a_run`: a
  10-minute-old reading of 62 % starts a run although the fake now says 100 %.

`cargo fmt --all --check` and clippy (both touched crates, tests, `-D
warnings`) are clean.

## Assumptions

- ASSUMPTION: right after a reset the `/usage` text is the known form without
  the "Current session:" line. It was not captured, here or in the issue.
- ASSUMPTION: "a few minutes" is less than 10 minutes, so the guard test uses a
  10-minute-old reading.
- ASSUMPTION: the freshness limit applies to starting runs only. No test asks
  for a change to what the board shows.

## Owner answers

none

## Next

- The issue suggests a test with a 30-minute-old reading. That would pass
  today: `READING_TTL_MINUTES` is 30, so such a reading is already expired.
  The test therefore uses 10 minutes.
- The 30 minutes are an owner decision (2026-12-24, on `READING_TTL_MINUTES` in
  `crates/b42-store/src/usage.rs`). Expected item 2 of the issue tightens it
  for starting runs. The fix should say so, and should say which number of
  minutes it picks (`ASSUMPTION` until the owner confirms it).
- `crates/b42-board/tests/cost.rs` treats a 29-minute-old reading as current.
  Lowering the shared constant would affect it.
- Fixing `parse` alone is not enough. `record` in
  `crates/b42-runner/src/plan_usage.rs` refuses a 5-hour reset time that is not
  in the future, and a missing session line names no reset time. The fix has to
  choose one, and `plan_window` only counts a reading before that time.
- `sys38_text_that_does_not_match_is_an_error_not_zero` must keep passing: 0 %
  is only for a result that is otherwise in the known form.
- Capture the real output at the next window reset and put it in the parse
  test.
