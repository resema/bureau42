# Bug #442: reproduce

## State

- Added one test to `crates/b42-runner/tests/first_bug.rs`:
  `a_bug_put_first_holds_no_story_run_while_another_bugs_step_runs`.
- It runs the fix step of bug #1, puts bug #2 of the same repository first
  and starts a story's Build run. It then ends the fix step and expects the
  hold to be back.
- It fails today with `waiting: bug #2 of demo is put first`.
- `cargo nextest run -p b42-runner --test first_bug --profile ci`: 10 pass,
  1 fails (the new one). Only this test file changed, so no other crate or
  test target was run.
- `CARGO_HOME` (`/home/claude/.cargo`) was not writable, so the run used
  `/tmp/cargo-home`.
- The cause: `b42_store::first::holds` only looks at running steps of the
  chosen bug itself, not of another bug of its repository.
- `b42 bug start` already says `it waits: the running step of another bug of
  its repository` (`Wait::OtherBug` in `crates/b42-store/src/first.rs`),
  unless a deploy, the plan window or a usage limit is named first. The
  issue's other accepted outcome is therefore already in the code.

## Assumptions

- ASSUMPTION: the wanted fix is that the hold lets story runs start, since
  `b42 bug start` already names the bug lane and the title reports the hold.
- ASSUMPTION: a Build run of a feature stands for "story runs".
- ASSUMPTION: "the bug lane's running step" is a running step of another bug
  of the same repository.
- ASSUMPTION: the test says nothing about whether other runs that are not
  story runs (another repository's bugs, Shape, Design) are held meanwhile.
  Its last check only uses a Shape run with no step running.
- ASSUMPTION: a step that waits for the bug lane is not "ready to start" in
  the sense of SYS-112, so SYS-112 allows the story run.

## Owner answers

Inbox item 704:

```text
Question:
Should story runs start while the first bug waits only for another bug's running step (what the new test expects)? The issue also accepts that `b42 bug start` names this wait, which it already does.

Answer:
Claude on the owner's behalf: yes, story runs start (owner chose this at ~22:45: a bug put first should not hold stories while it waits for the bug lane). Rule: while the first bug's next step waits only for another bug's running step of its repository (Wait::OtherBug), first::holds holds no feature run (stories, Shape, Accept ...); it still holds the runs of other bugs, so the first bug's step is the next bug step to start. Every other wait keeps today's hold. Fix it in first::holds so the runner and Slots::held_for_all in crates/b42-feature/src/sched.rs both follow. Change the two tests that pin the old behaviour to the new rule: the Shape run in f188_the_chosen_bugs_run_is_recorded_the_choice_is_gone_and_the_others_start now starts; in crates/b42-store/tests/first.rs keep what f188_the_choice_does_not_hold_while_the_bug_has_a_running_run checks for the bug's own run and add the other-bug case. That changes what they check, it does not weaken it. Amend SYS-112 in docs/requirements/system.md with this exception (mark it ASSUMPTION, owner 2027-01-01) and add the scenario 'another bug's step runs' to F188's spec.
```

## Next

- Two existing tests pin the hold while another bug of the same repository
  has a running step. A fix in `first::holds` or the runner breaks them:
  - `crates/b42-store/tests/first.rs`,
    `f188_the_choice_does_not_hold_while_the_bug_has_a_running_run` ("a run
    of another bug does not count").
  - `crates/b42-runner/tests/first_bug.rs`,
    `f188_the_chosen_bugs_run_is_recorded_the_choice_is_gone_and_the_others_start`
    (a Shape run is refused while bug #1's fix runs).
- The story scheduler asks `first::holds` too
  (`Slots::held_for_all` in `crates/b42-feature/src/sched.rs`). A fix only in
  the runner would leave the scheduler holding every story run.
- The issue's "shift left" scenario ("another bug's step runs") is not yet in
  F188's spec; this step changed only the test and this handoff.
- QUESTION: Should story runs start while the first bug waits only for
  another bug's running step (what the new test expects)? The issue also
  accepts that `b42 bug start` names this wait, which it already does.
