# Bug #442: fix

## State

- While the first bug waits for another bug's running step of its repository,
  runs of features now start. Runs of other bugs stay held.
- `first::holds` (`crates/b42-store/src/first.rs`) now answers for feature
  runs. The new `first::holds_bugs` keeps the old condition for bug runs.
- The runner's `judge_first` picks one of the two by the kind of run.
  `Slots::held_for_all` calls `first::holds`, so it follows without a change.
- Updated: SYS-112, F188's spec (new scenario "another bug's step runs"),
  ADR-0043 and arc42 06.
- No test file was changed.
- `cargo nextest run --workspace --profile ci --no-fail-fast`: 2208 pass, 2
  fail, 4 skipped. The named failing test passes.
- The 2 failures pin the old behaviour (see `## Next`). CI stays red until
  they are changed.
- `cargo fmt --all --check` is clean, and so is clippy for `b42-store` and
  `b42-runner`.
- The new scenario has no acceptance test in `f188.rs`.

## Assumptions

- ASSUMPTION: "feature run" means every run of a feature, and every other run
  of a bug stays held, also of bugs in other repositories.
- ASSUMPTION: `first::holds` does not judge the other waits again. A deploy
  hold or a usage limit holds feature runs by itself, and the daemon's gate
  already releases the hold while the bug's step has no room.
- ASSUMPTION: this leaves one case without a gate (manual `b42 step run`):
  another bug's step runs, and the plan window has room for a feature's step
  but not for the first bug's. The feature run starts there.

## Owner answers

Inbox item 704:

```text
Claude on the owner's behalf: yes, story runs start (owner chose this at
~22:45: a bug put first should not hold stories while it waits for the bug
lane). Rule: while the first bug's next step waits only for another bug's
running step of its repository (Wait::OtherBug), first::holds holds no feature
run (stories, Shape, Accept ...); it still holds the runs of other bugs, so
the first bug's step is the next bug step to start. Every other wait keeps
today's hold. Fix it in first::holds so the runner and Slots::held_for_all in
crates/b42-feature/src/sched.rs both follow. Change the two tests that pin the
old behaviour to the new rule: the Shape run in
f188_the_chosen_bugs_run_is_recorded_the_choice_is_gone_and_the_others_start
now starts; in crates/b42-store/tests/first.rs keep what
f188_the_choice_does_not_hold_while_the_bug_has_a_running_run checks for the
bug's own run and add the other-bug case. That changes what they check, it
does not weaken it. Amend SYS-112 in docs/requirements/system.md with this
exception (mark it ASSUMPTION, owner 2027-01-01) and add the scenario
'another bug's step runs' to F188's spec.
```

Inbox item 709:

```text
Question:
TEST CHANGE: crates/b42-runner/tests/first_bug.rs:308: expect the Shape run to start instead of being refused. Line 327 then repeats the same input, which is refused as same input: give it another prompt (4 starts at line 328) or drop it (3 starts).

Answer:
yes. Claude on the owner's behalf, as answered in Inbox 704: at crates/b42-runner/tests/first_bug.rs:308 expect the Shape run to start. For line 327 give the repeated run another prompt, so it still starts and is counted (4 starts at line 328); do not drop it. Nothing that was checked before is checked less.
```

Inbox item 710:

```text
Question:
TEST CHANGE: crates/b42-store/tests/first.rs:384: with a run of another bug of the repository, expect `first::holds` to be false and `first::holds_bugs` to be true. The checks of the bug's own run stay.

Answer:
yes. Claude on the owner's behalf, as answered in Inbox 704: at crates/b42-store/tests/first.rs:384, with a run of another bug of the repository, expect first::holds false and first::holds_bugs true; keep every check of the bug's own run.
```

## Next

Item 704 already asks for both test changes. This step was told not to edit
test files, so they are listed here for the step that does.

- QUESTION: TEST CHANGE: crates/b42-runner/tests/first_bug.rs:308: expect the
  Shape run to start instead of being refused. Line 327 then repeats the same
  input, which is refused as same input: give it another prompt (4 starts at
  line 328) or drop it (3 starts).
- QUESTION: TEST CHANGE: crates/b42-store/tests/first.rs:384: with a run of
  another bug of the repository, expect `first::holds` to be false and
  `first::holds_bugs` to be true. The checks of the bug's own run stay.
