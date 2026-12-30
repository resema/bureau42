# Reproduce #205: a conflicting branch is queued again without main

## State

- Added one failing test, `crates/b42-bug/tests/bug205.rs`:
  `bug205_a_branch_in_conflict_with_main_is_not_queued_again_without_main`.
  No other code changed.
- It runs the real `Lane` on the fake ports. The first queue entry ends
  `Failed` with "conflict with main". It wants no second entry unless a step
  run after the conflict had `main`: as its base branch, or as the branch to
  merge.
- It fails today: after the conflict the only run is `fix` on `bug/7` with no
  merge branch, and the pull request is queued again.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1127 tests, 1126 passed, this 1 failed, 1 skipped.
- The cause is in `Lane::queued` (`crates/b42-bug/src/lane.rs`). Every
  `Failed` or `Cancelled` entry goes back to `red`, whatever the detail, and
  `fix` runs with `base_branch` set to the bug branch.
- The issue's assumption that features and stories behave the same way does
  not hold in the code. A feature runs `Step::Rebase`
  (`crates/b42-feature/src/rebase.rs`) and a story runs `Step::Resolve`
  (`crates/b42-feature/src/story.rs`), both with `main` as the branch to
  merge. Their tests were run and pass.

## Assumptions

- ASSUMPTION: the fix brings `main` in through a step run (`merge_branch`
  `main`, or `base_branch` `main`). A branch updated by some other port call
  is not seen by this test, which then needs that signal added.
- ASSUMPTION: a second Fix commit on the bug branch stands for what happened
  before queue entry 69. The issue says only that the merge base had not
  moved.
- ASSUMPTION: a lane that does not queue again (for example, one that raises
  an Inbox item at once) is acceptable to this test.

## Owner answers

none

## Next

- The fix can follow the story lane's `Resolve` path, matching the queue's
  text "conflict with main" (`QUEUE_CONFLICT` in `rebase.rs`).
- A fix that uses a step the test has no script for still has its run
  recorded, but the fake then returns an error and nothing is queued. The
  test passes in that case without showing that the branch gets resolved and
  merged, so the fix should add a test for that path.
- Not covered by the test:
  - Expected 2 is covered only as far as the branch is not queued unchanged.
    How `queue_retries` is counted is not checked.
  - Expected 3, the Inbox item naming the conflicting files. The queue's
    detail holds no file names, so the fix has to get them from elsewhere,
    for example from the step that tries the merge.
  - `retry` on the Inbox item, which also reruns `fix` without `main`.
