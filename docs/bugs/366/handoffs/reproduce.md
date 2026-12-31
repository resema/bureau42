# Reproduce handoff, bug #366

## State

I added two failing tests, one for each lane, and fixed nothing.

- `crates/b42-bug/tests/bug366.rs`,
  `an_approved_test_change_goes_to_reproduce_not_to_fix`: Fix asks to change
  a line of the bug's test, CI stays red, the owner answers yes. The next run
  is Fix; the test expects Reproduce.
- `crates/b42-feature/tests/bug366.rs`,
  `an_approved_test_change_goes_to_test_not_to_build`: the same for a story.
  The next run is Build; the test expects Test.

Both tests also expect the owner's note in the context pack of that run.

I ran the tests of `b42-bug`, `b42-feature` and the crates that depend on
them: 1302 run, 1300 passed, and only these two failed, each on the step of
the run after the answer. `cargo fmt --all --check` is clean, and so is
clippy on the tests of `b42-bug` and `b42-feature`.

## Assumptions

- ASSUMPTION: the proposal in the issue is the expected behaviour: after a
  yes, the Test step (stories) or the Reproduce step (bugs) runs next. The
  issue says the design is not decided.
- ASSUMPTION: a test change question is an ordinary `QUESTION:` item that
  names the test file and line, approved with `answer` and a note that says
  yes. No marker or option for it exists today.
- ASSUMPTION: the two lanes show the bug well enough. The tests do not cover
  the Resolve or merge runs.
- ASSUMPTION: the tests need not check the limit to the named lines, because
  how that limit is enforced is not designed.

## Owner answers

none

## Next

- QUESTION: How does the lane know that a yes approves a test change? The new
  tests give it only a question that names the test file and line, and the
  note "Yes, change that line." If you want an explicit marker or option, both
  tests must be changed before Fix runs, because Fix may not change them.
- QUESTION: Must the daemon reject a Test or Reproduce run that changes more
  than the named lines, or is telling the step in its prompt enough? The new
  tests check neither.

Notes for the Fix step:

- In the bug lane, a second Reproduce run meets `foreign_work`
  (`crates/b42-bug/src/lane.rs`): the branch already holds the Fix commit,
  which it does not count as its own. It also force-pushes the branch.
- Today's Reproduce checks expect a new failing test, and a changed line in an
  existing test adds none (`check_red` in the same file).
- A rerun of Test must likewise keep what Build already pushed, or say why it
  may be dropped.
