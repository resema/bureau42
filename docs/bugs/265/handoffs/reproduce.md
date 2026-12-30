# Bug #265: reproduce

## State

- Added one test in
  `crates/b42-queue/tests/migrations_main_moves.rs`:
  `bug265_a_number_main_takes_during_ci_does_not_land_twice`.
- It fails now: `main` ends with both `0047_bug_resume_queued.sql` and
  `0047_questions.sql`. The other 35 tests of `b42-queue` pass. The
  full workspace suite was not run.
- How it happens: pull request 2 is queued and no number is taken when
  the queue updates it. While it waits for CI, pull request 1 is merged
  past the queue with the same number. The queue then merges pull
  request 2 without looking at the numbers again.
- This is not the path of the two cases in the issue. There the pull
  request's CI went red. The test shows a path where no CI sees the
  collision and `main` breaks.
- The queue already renumbers a number that is taken when it updates the
  branch (bug #173, `crates/b42-queue/tests/migrations.rs`).
- A unit test over the migrations folder was not added: it passes today,
  because the folder has no two files with one number.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: a merge past the queue (by hand or
  `scripts/mergechain.sh`) while the queue waits for CI is part of this
  bug.
- ASSUMPTION: the previous attempt's tests passed on the current code;
  its note says only that they did not fail.
- ASSUMPTION: the fix may renumber the file or refuse the entry. The test
  only demands that `main` never gets one number twice, and that pull
  request 1 is merged.

## Owner answers

none

## Next

- Fix: before the queue merges, it has to check the numbers against the
  `main` of that moment, not the one it saw at the update
  (`crates/b42-queue/src/engine.rs`, `process`). A check cannot close
  the gap between that look and the merge completely.
- Not covered by the test: CI that runs before the queue, on a pull
  request or on a lane branch that merged `main`. Nothing renumbers
  there.
- The fix can add the unit test over the migrations folder that the issue
  asks for.
- QUESTION: Should #265 also cover collisions before the queue (for
  example by naming migrations by timestamp), or only keep them off
  `main` through the queue?
