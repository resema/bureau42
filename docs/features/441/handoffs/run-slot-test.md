# 441 run-slot, Test step

## State

- New tests in `crates/b42-runner/tests/bug_slot.rs` (9): cap 2, cap 1,
  second run of one bug, manual run not counted, refused chosen bug keeps the
  choice, early judgment before cloning, plan window refusal first, and two
  races at the reservation (last slot, same bug).
- New tests in `crates/b42-wire/tests/agent.rs` (3): every bug lane run takes a
  slot and no feature run does; no free slot is a wait; a running run of the
  bug is a wait.
- Changed the five listed tests as the story says.
- One stub: `StepSpec::taking_bug_slot(self) -> Self`, `todo!()`, in
  `crates/b42-runner/src/spec.rs`.
- Ran `b42`, `b42-agents`, `b42-runner`, `b42-wire`, `b42d` and
  `b42-acceptance`: 786 tests, 769 passed, 17 failed. The 17 are the new and
  changed tests. Clippy on `b42-runner` and `b42-wire` with all targets printed
  no warning.
- Most of the 17 stop at the stub. I also ran `bug_slot.rs` once with the stub
  call taken out: 8 of 9 failed on the missing behaviour. The plan window test
  passed, as the window already refuses today; it guards the order of the
  refusals and fails now only through the stub.
- No run has passed the new assertions end to end, as the code does not exist.
- The default `CARGO_HOME` was not writable here; I ran Cargo with
  `CARGO_HOME=/tmp/cargo-home`.
- The scenarios of the feature's acceptance demo need the daemon; story
  `lane-tasks` covers them in `f441.rs`. No test for them here.

## Assumptions

- ASSUMPTION: the way a `StepSpec` says it takes a slot is the builder
  `taking_bug_slot()`; `StepSpec::new` and `for_feature` take none.
- ASSUMPTION: the two refusals are `RunnerError`s. The tests name no variant;
  they only reject `UsageGuard`, `UsageLimit`, `Held`, `Paused`, `BugFirst`
  and `SameInput` for them.
- ASSUMPTION: a second run of a bug is refused by hand too (from the story).
- ASSUMPTION: a manual run takes no slot and the cap does not refuse it.
- ASSUMPTION: in `first_bug.rs` the chosen bug's run is left without a slot, as
  with the cap of 1 taken a slot-taking run would be refused. The other bug's
  run after it takes one.
- ASSUMPTION: `b42 step run` and the deciding run take no slot because they
  build their spec with `StepSpec::new` and add nothing. No test drives
  `cli.rs` or `auto.rs`.

## Owner answers

none

## Next

- Replace the `todo!()` and set the slot in `agent.rs` for bug lane runs only.
  The merge of the default branch is a `Fix` with `merge_branch`; the approved
  test change is a `Reproduce`. `Rebase` is a feature's step.
- Add the two new refusals to the waits in `agent.rs` (`PlanWindowHeld`).
- The race tests lock `step_runs` in exclusive mode so that no run is recorded
  before both passed the early judgment. The early judgment must not write to
  `step_runs`, and the reservation must judge under the plan window's lock.
- The early and the late judgment come after the plan window or budget.
