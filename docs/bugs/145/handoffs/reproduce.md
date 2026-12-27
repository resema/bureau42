# Reproduce #145: the guard holds runs on an estimate of the plan usage

## State

- Added one failing test, `crates/b42-runner/tests/bug145.rs`:
  `bug145_an_expired_reading_is_read_anew_and_the_estimate_holds_nothing`.
  No product code changed.
- Setup: a last reading of 6 % that is 31 minutes old, runs of the last 5 hours
  of 6.675 pu in a 2.5 pu window, and a fake `claude` that says 10 %. It
  expects the run to start and 10 % to be the newest recorded reading.
- It fails today with `plan window at 267 % (estimate: 6.67 of 2.50 pu)`.
- Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`, after
  `b42-postgres`): 942 tests, 941 passed, this 1 failed, 1 skipped.
- `cargo fmt --all --check` and
  `cargo clippy -p b42-runner --tests -- -D warnings` are clean.
- The rejection of the previous attempt showed only the Postgres server log of
  the CI job, with no test name and no failed command. I could not tell from it
  why that attempt was rejected.

## Assumptions

- ASSUMPTION: the fix runs `claude` found on `PATH`, from
  `run_step_with_window` or something it calls. The test puts its fake there,
  in a child process of its own. If the reader is injected by the caller
  instead, the test needs that fake passed in; its assertions stay.
- ASSUMPTION: the fake may answer any arguments with the same JSON, so the test
  does not check how `claude` is called.
- ASSUMPTION: one test of the case the issue names under "How to show it" is
  enough to show the bug. A reset window, an unreadable answer (no run starts,
  log and cost pane say why), the once-a-minute limit, the cost pane and the
  cost line have no test here.

## Owner answers

- The owner's decision of 2026-12-26, from the issue: "read the actual usage,
  do not estimate."

## Next

- Cause: `window_on` (`crates/b42-store/src/usage.rs`) starts from
  `estimate_on` and replaces it only with a reading that is at most 30 minutes
  old and not reset. A held guard starts no run, so no new reading arrives.
- Tests must never call the real `claude`. Once the fix reads on a missing or
  expired reading, existing tests that seed no valid reading would reach it,
  so they need a fake too.
- Existing tests that expect the estimate as fallback contradict the owner's
  decision and need to change: in `crates/b42-store/tests/usage.rs`,
  `crates/b42-runner/tests/rate_limits.rs`
  (`real_usage_a_stale_reading_falls_back_to_the_estimate`) and
  `crates/b42-board/tests/cost.rs`.
- SYS-38 and ADR-0013 (decision 4) change with the fix.
