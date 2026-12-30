# Bug #266: reproduce handoff

## State

One test shows the bug and fails on the current code. No product code is
changed.

- `crates/b42-agent-claude/tests/bug266.rs`: `parse` of the two lines captured
  in the issue errors with "has no current session in the known form". It
  should give a 5-hour window of 0 % with no reset time.
- I ran `cargo nextest run -p b42-agent-claude --profile ci`: 13 passed, only
  the new test failed. `cargo fmt --all --check` and clippy on that crate
  (tests, `-D warnings`) are clean. I did not run the whole workspace.

Seen while reading `line` in `plan_usage.rs`, not covered by the test: the
captured week line says `resets Jan 5, 2027 at 2pm`. The parser takes
`5, 2027` as the day, so it cannot read that line and `seven_day` is `None`.

## Assumptions

- ASSUMPTION: the `result` text is the two lines shown in the issue. Any header
  line the CLI may print above them is left out.
- ASSUMPTION: only a bare line at 0 % is read as unused (from the issue). The
  existing `sys38_text_that_does_not_match_is_an_error_not_zero` keeps
  `Current session: 10% used` an error.
- ASSUMPTION: "no reset time" means `ResetTime::unnamed()`, as for #208.

## Owner answers

none

## Next

- The fix must not require a readable week line for the bare session line.
  #208's rule does (`seven_day.is_some()`), and with the captured year form
  that would leave this test failing.
- #208's handling of an unnamed reset time in the runner should cover this
  case too, so no runner test was added.
- Shift left: only the just-after-reset output here was captured from the CLI.
  The #208 text (before first use) was not captured, and the mid-window text in
  `plan_usage.rs` has no recorded source. Capture both and add them to the
  parser's tests.
- QUESTION: Should the fix for #266 also read a reset date with a year
  (`Jan 5, 2027 at 2pm`)? Without it the weekly usage in the captured output is
  not read. A 5-hour reset printed that way around New Year would likely fail
  the whole reading and hold runs (ASSUMPTION: the CLI adds the year there
  too). I recommend yes, in this fix or as its own bug before Dec 31.
