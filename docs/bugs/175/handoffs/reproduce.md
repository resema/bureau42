# Reproduce #175: a deploy does not wait for a finished step's save

## State

- Added one failing test to `crates/b42/tests/deploy.rs`:
  `sys64_bug175_a_deploy_waits_until_a_finished_step_is_saved`. No other
  code changed.
- The test runs the real `StoryLane` on a story in `building`. A trigger
  makes the save of `green_sha` wait for an advisory lock the test holds, so
  the Build has ended and pushed, but its result is not stored. Then
  `deploy` starts.
- It fails today: the deploy goes from `waiting` to `backup` without waiting
  for the save.
- After `b42-postgres`, `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1033 tests, 1032 passed, this 1 failed, 1 skipped.
- There is no Docker here. The deploy therefore fails at `pg_dump`, which is
  after the wait under test. The two older tests in that file return early
  without the database container, so their PASS here proves nothing.
- With a throwaway change that made `wait_idle` also count ungranted advisory
  locks, the new test passed. The change was reverted. It is not a fix.
- The path with the container (deploy ends `done`) has not been run.

## Assumptions

- ASSUMPTION: the fix lets `deploy` see the busy lane through the database
  the two share. A signal kept only in the daemon's memory cannot work, as
  the deploy is another process.
- ASSUMPTION: the busy state is marked in `StoryLane` (`tick`) or read from
  what it writes. The test calls `tick` directly with a fake runner, so a
  mark set only by the scheduler, the daemon or the real runner is not seen.
  A fix placed there needs the test to drive that layer.
- ASSUMPTION: a mark written to the story's row just before or during the
  save does not work: it is not committed while the save waits.
- ASSUMPTION: the story lane is enough to show the bug. Test, Cut, Design,
  Shape, Accept and the bug lane were not checked.
- ASSUMPTION: a crash or a manual `b42 down` in the window is outside this
  bug, as the issue says.

## Owner answers

none

## Next

- Make the deploy's wait (`wait_idle` in `crates/b42/src/deploy.rs`) also
  cover a lane that has a finished step whose result is not saved. Keep the
  hold, and the wait for running steps and merges.
- The test expects the journal to stay `waiting` while the save is blocked,
  then the deploy to reach `backup`, the story to have `green_sha`, and no
  second Build run.
- A run stored `succeeded` alone does not say whether its lane has saved. The
  test inserts such a `step_runs` row, as run 230 had.
- Run the test once where the test database container exists (CI does).
