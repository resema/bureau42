# Reproduce #233: the usage guard ignores the seven day window

## State

Two failing tests show the bug. Nothing else changed; the bug is not fixed.

- `crates/b42-store/tests/bug233.rs`: limit 95, five_hour 2 %, seven_day
  96 %. It fails at `w.held()`, which is false. After that it also checks
  that `frees_at` is the seven day reset and that `guard` holds.
- `crates/b42-board/tests/bug233.rs`: the status line for the same window
  says `runs wait at 95 %`. It does not say that runs are held, which window
  holds or when it frees.

Ran `b42-postgres`, then
`cargo nextest run -p b42-store -p b42-board --profile ci -E
"test(issue233)" --no-fail-fast`: 2 run, 2 failed. The rest of the workspace
tests were not run.

Cause, from reading the code: `PlanWindow::held()` in
`crates/b42-store/src/usage.rs` compares only `share()`, the 5 h figure, with
the limit. `seven_day` is filled by `window_on` but never judged.

## Assumptions

- ASSUMPTION: while the seven day window holds, `PlanWindow::frees_at` is its
  reset, in the format of `seven_day.frees_at` (weekday and time). The store
  test requires this.
- ASSUMPTION: the status line may name the window in any of these ways:
  `seven day`, `seven-day`, `7 day`, `7-day`, `7 d` or `week`.
- ASSUMPTION: one `usage_limit_percent` applies to both windows, as the issue's
  expected behaviour says.

## Owner answers

none

## Next

- Fix `held()` so that either window holds. Also check what follows from it:
  `refused` in `crates/b42-runner/src/runner.rs` (the refusal text),
  `waits_for` in `crates/b42-store/src/first.rs`, and `line` and the cost
  pane in `crates/b42-board`. They only know the 5 h share and reset.
- When both windows are at the limit, the hold ends at the later reset. No
  test covers this case.
- No test covers the refusal text of the runner or the cost pane.
- The issue mentions F190 (a limit per agent CLI): it must keep both windows
  for Claude.
