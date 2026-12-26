# Reproduce #137: shipped stories missing from "shipped today"

## State

- Added two failing tests. No product code changed.
  - `crates/b42/tests/status.rs`:
    `bug137_status_line_counts_todays_shipped_stories_and_their_cost`.
    It prints `1 shipped 0.11 pu`, expected `3 shipped 0.37 pu`.
  - `crates/b42-board/tests/db.rs`:
    `bug137_shipped_today_has_todays_shipped_stories_and_their_cost`.
    The list holds only `bug 10`, expected `bug 10`, `story a` and `story b`.
    The cost assertion comes after the list one, so it did not run.
- Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`,
  after `b42-postgres`): 937 tests, 935 passed, these 2 failed, 1 skipped.
- Both tests also seed a story shipped two days ago, a story still building
  and a feature `shape` run without a story. None of them may count.

## Assumptions

- ASSUMPTION: a shipped story counts as one item, and its cost is all
  `step_runs` with its `feature_id` and `story_id`, whatever day they ran.
- ASSUMPTION: feature runs without a `story_id` (such as `shape`) are not
  part of "shipped today" cost.
- ASSUMPTION: the board shows a shipped story under its own title. The tests
  do not fix its reference, order, duration, PR, commit or typed-into mark.
- ASSUMPTION: "today" for stories means the same day boundary that bugs use
  now.

## Owner answers

none

## Next

- The fix is in `read` in `crates/b42/src/status.rs`, and in `shipped_today`
  and `shipped_cost` in `crates/b42-board/src/db.rs`.
- The doc comments there speak of bugs only. The one on
  `Status::shipped_today` says features ship only from G3 on; update them
  with the fix.
- The fix step should choose the story's board reference. Elsewhere on the
  board a story is named like `demo F4.2`.
