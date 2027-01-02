# Bug #468: reproduce handoff

## State

- Added `crates/b42-runner/tests/bug468.rs` with two tests. Both fail now:
  - `a_lost_run_does_not_block_its_rerun`: a feature's Build run is marked
    lost by `mark_lost_runs`, the same request runs again and is refused with
    "step run 1 already has the same input (bug 1, step build)".
  - `the_same_input_refusal_of_a_feature_names_a_feature`: the refusal of a
    feature's run says "bug", not "feature".
- The bug is not fixed. No product code changed.
- Ran the tests of `b42-runner`, `b42`, `b42-agents`, `b42-wire`, `b42d` and
  `b42-acceptance`: 768 run, 765 passed, 3 failed, 1 skipped.
  - Two failures are the new tests.
  - The third was `f149 the_owners_order_not_the_issue_number` ("no b42d
    ready within 20s"). All 9 tests of `f149` passed when run alone.
- `cargo clippy -p b42-runner --tests -- -D warnings` was clean.

## Assumptions

- ASSUMPTION: the lane's automatic rerun after a restart is the same request
  to `run_step` (same prompt, pack and base), so the test calls it directly
  and does not drive a whole lane.
- ASSUMPTION: a run lost at a restart can be simulated by setting a finished
  run back to `running` and then calling `mark_lost_runs`.
- ASSUMPTION: the exact wording for a feature is free; the test only requires
  "feature" and no "bug" in the message.

## Owner answers

none

## Next

- A likely fix has to cover `lost` in two places. This is from reading the
  code, not tried:
  - `same_input` in `crates/b42-runner/src/runner.rs` skips only
    `usage-limit` and `rate-limit`.
  - The unique indexes `step_runs_bug_step_input` and
    `step_runs_feature_step_input` skip the same two (migration
    `0062_rate_limit.sql`), so a new migration is needed.
- The message is `RunnerError::SameInput` in
  `crates/b42-runner/src/error.rs`. It always says `bug`, and the runner
  passes the feature's id into that field for a feature's run.
