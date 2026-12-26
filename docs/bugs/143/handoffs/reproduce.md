# Reproduce #143: a running agent step stalls the repository's other bugs

## State

- Added two failing tests to `crates/b42-wire/tests/daemon.rs`. No product
  code changed. Both hold the reproduce step of issue 7 of repo `slow` at the
  `SlowRunner` gate, then run passes with the gate shut for up to 5 s.
  - `bug143_a_green_fix_moves_on_while_another_bug_of_the_repo_runs_a_step`:
    issue 8 is in `fixing` and its CI turns green. It stays `fixing`.
  - `bug143_a_new_issue_is_recorded_while_a_step_of_the_repo_runs`: issue 9
    is opened during the step. No `bugs` row appears.
- Both also assert that no second agent step of `slow` starts.
- Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`, after
  `b42-postgres`): 941 tests, 939 passed, these 2 failed, 1 skipped.
- `cargo fmt --all --check` and `cargo clippy -p b42-wire --tests` are clean.

## Assumptions

- ASSUMPTION: "at the next pass" may be tested with repeated passes (every
  25 ms), so that a first tick of issue 8 that is still running does not make
  the test flaky.
- ASSUMPTION: the waiting bug having the lower id (recorded before the bug
  whose step runs, as #134 was before #137) is enough to show the stall.
- ASSUMPTION: the CI wait stands for the queue wait and the owner answer too;
  those two have no test of their own.

## Owner answers

none

## Next

- The cause is as the issue says: `run_lane` ticks the bugs one after another
  (`crates/b42-wire/src/daemon.rs`), `tick` awaits the agent step inline
  (`crates/b42-bug/src/lane.rs`), and `pass` skips a repository whose lane
  still runs.
- The existing test `sys14_a_long_step_of_one_repo_does_not_block_another_and_`
  `is_not_started_twice` asserts that a second pass starts only one task
  ("only the fast repo starts again"). A fix that starts a new task for a
  repository with a running step would fail it. That assertion counts tasks;
  what it protects is that the step is not started twice.
- Keep: one agent step per repository at a time, and never two tasks on one
  bug (`tick` saves the whole row).
