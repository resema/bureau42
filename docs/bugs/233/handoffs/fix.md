# Fix #233: the usage guard holds on either window

## State

New runs now wait while the 5-hour or the seven day window is at
`usage_limit_percent` or above.

- `crates/b42-store/src/usage.rs`: `held()` judges both windows. `week_hold()`
  says which windows hold and when the hold ends. `frees_at` is the latest
  reset of what holds. The new field `five_hour_frees_at` keeps the 5-hour
  reset for the pane header.
- The window is named, with its reset, in the status line, the cost pane, the
  runner's refusal, the story scheduler's log and the wait of a bug put first.
- SYS-38, ADR-0013 (new amendment) and `README.md` say the same.
- I changed one assertion in a unit test inside
  `crates/b42-board/src/cost_render.rs`. It required the pane to say
  `no guard on it`, which is no longer true. It now requires
  `runs wait at 85 %`. No file under `crates/*/tests/` changed.

`b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1279 passed,
3 skipped. `cargo clippy --workspace --all-targets -- -D warnings` is clean.

No test covers both windows at the limit, a hit usage limit beside a full week,
the refusal text, the cost pane or the bug-first wait for the week.

## Assumptions

- ASSUMPTION: one `usage_limit_percent` applies to both windows, the default of
  85 included.
- ASSUMPTION: the usage expected of runs in flight is counted against the
  5-hour window only, as the size of the week window in pu is not known. Runs in
  flight can so take the week past the limit.
- ASSUMPTION: without a valid seven day reading, the week holds nothing. The
  guard still needs a valid 5-hour reading to start a run.

## Owner answers

none

## Next

- A host with the week at or above its limit starts no run after this is
  deployed, until the weekly reset.
- The issue says the lane was stopped by hand with a deploy-hold row. I did not
  look at or change the live database, so check whether that row is still there.
- F190 (a limit per agent CLI) must keep both windows for Claude.
