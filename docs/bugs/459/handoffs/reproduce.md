# Handoff: reproduce #459

## State

- Added `crates/b42-wire/tests/bug459.rs` with three tests. All three fail
  on this commit, each with the detail `the step ran longer than 0 s` (the
  test limit is 200 ms):
  - `bug459_a_timeout_says_the_run_had_not_committed`
  - `bug459_a_timeout_says_the_run_had_committed`
  - `bug459_a_timeout_says_the_run_ran_beside_others`
- `cargo fmt --check` for `b42-wire` and `clippy -D warnings` for the new
  test pass. Only the new test binary was run: no product code changed.
- `/home/claude/.cargo` was not writable, so Cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.
- The measurement the issue asks for first is NOT done. I did not have the
  live `step_runs` rows or transcripts, only the test database. Nothing here
  says why the 11 runs timed out or how many had committed.
- The tests cover the "Shift left" part only: what a timeout report says.
  They do not show that a step exceeds the limit, or why.
- In the code:
  - The detail is built in `crates/b42-wire/src/agent.rs` from the limit
    alone. The run's commits are already at hand there (`o.commits`).
  - The limit is one value for all steps: `B42_STEP_TIMEOUT_S`, default 1200.
  - `crates/b42-runner/src/runner.rs` kills at the deadline whether or not
    the run has committed. I saw no grace from #455 in this checkout.

## Assumptions

- ASSUMPTION: the bug can be shown by the missing facts in the timeout
  detail, since the limit is not to change before the measurement.
- ASSUMPTION: the wording the tests look for ("not committed", "committed",
  "beside") is my choice. The fix may change wording and tests together.
- ASSUMPTION: "beside others" means another `step_runs` row that is running
  at the same time. The test seeds one such row.
- ASSUMPTION: the tests do not check how long the run ran beside others or
  how many runs there were, although the issue suggests saying how long.

## Owner answers

Inbox item 737:

```text
Question:
Who runs that measurement? The choice between a longer limit per step kind, fewer runs at once and smaller stories waits for its result.

Answer:
Claude on the owner's behalf: this step runs it, read-only: step_runs (wall_s, exit_reason, started_at/ended_at overlap) and the transcripts of the timed-out runs of the last 7 days. For each: committed by the limit or not, the same step's length when it succeeded, runs at once. Put the table in the handoff and the issue. Then build the smallest fix it supports; a longer limit per step kind is fine, and fewer runs at once or a split of a story goes to the owner first (cost and plan).
```

## Next

- Fix step: put "had committed" or "had not committed" and the concurrent
  runs into the timeout detail. Do not change the limit on this evidence.
- The measurement still has to be done by someone with the live database:
  for each timeout of the last 7 days, whether it had committed, how long the
  same step of the same story took when it succeeded, and how many runs ran
  at once.
- QUESTION: Who runs that measurement? The choice between a longer limit per
  step kind, fewer runs at once and smaller stories waits for its result.
