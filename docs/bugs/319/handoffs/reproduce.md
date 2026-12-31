# Bug #319: reproduce

## State

- Added `crates/b42-feature/tests/bug319.rs` with two tests. No code changed.
- Both fail on the current code with `closed: []`: the feature becomes
  `accepted` and its issue is never closed.
  - `bug319_an_accepted_feature_closes_its_issue_once`: one close, naming
    `#101` and `mergesha`, no extra comment, no second call on a later pass.
  - `bug319_a_failed_close_is_tried_again_on_a_later_pass`: the forge is
    down on the first pass, the feature is still `accepted`, a later pass
    closes the issue once.
- Run for `b42-feature`, `b42`, `b42-board`, `b42-acceptance`, `b42-wire` and
  `b42d`: 879 tests, 877 passed, only these two failed. After that run one
  line of the new file was reformatted for `cargo fmt`.
- Read in the code: `Scheduler::run_accepts` ticks only `built` features, and
  `AcceptLane::tick` stops for any other state. A retry needs a new path.
- Read in the code: `GitHub::close` in `crates/b42-wire/src/github.rs` posts
  the comment first and then closes as `completed`.

## Assumptions

- ASSUMPTION: the comment text is free; the tests only ask for `#<pr>` and
  the full merge sha as the fake code host gives it.
- ASSUMPTION: the close goes through `IssueForge::close` of the forge given
  to `AcceptLane::new`, as one call with the comment.
- ASSUMPTION: the "later pass" is `Scheduler::run_repo`. A fix that retries
  from another daemon pass has to adapt the tests.

## Owner answers

- From the bug text, 2026-12-30: «file this as a bug».

## Next

- Expected point 3 (closed by hand: no second comment) has no test, since it
  holds today while nothing closes at all. The fix should ask `closed_as`
  before closing and add that test.
- Because `GitHub::close` comments before it closes, a failure between the
  two would post the comment again on retry. The fix has to guard this to
  keep "one comment".
- The "shift left" rule for the feature spec template is not part of this
  step.
