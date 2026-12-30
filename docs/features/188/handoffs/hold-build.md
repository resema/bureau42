# Build hold of #188: handoff

## State

- While the choice holds, `run_step` refuses every run but the reproduce or
  fix run of the chosen bug, with the new `RunnerError::BugFirst`. It checks
  before cloning and again in the reservation transaction.
- Recording the chosen bug's reproduce or fix run deletes the choice in that
  transaction.
- `agent.rs` turns `BugFirst` into `PlanWindowHeld`.
- `Slots::take` in `sched.rs` gives no story a slot while the choice holds.
- arc42 08 "Holds on new runs" now says which holds stop the merge queue.
- `cargo nextest run --workspace --profile ci`: 1264 passed, 3 skipped.
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.
- The CI output given to this step shows database log lines and no failed
  test or build error. I took nothing from it beyond that.

## Assumptions

- ASSUMPTION: the chosen bug's reproduce or fix run ends the choice also when
  the choice does not hold at that moment (the bug is `reproducing`).
- ASSUMPTION: the choice is not restored when the recorded run then fails,
  also when its container never started and the run row is removed. ADR-0043
  says a first run that fails is no longer first.
- ASSUMPTION: a run of the chosen bug refused as the same input records
  nothing, so the choice stays.
- ASSUMPTION: a run under both a deploy hold and the choice is told about the
  deploy. Under both a full plan window and the choice, the early check names
  the choice.
- ASSUMPTION: the wait reads `waiting: bug #<issue> of <repo> is put first`.

## Owner answers

- Owner, 2026-12-27 (from the story): a deploy hold also holds new merges;
  only the bug put first, the plan window and the usage limit leave the
  merge queue alone. A pause holds new merges too, and the text keeps that.

## Next

- Nothing here deletes a choice that can never start. That is the bug lane's
  part (ADR-0043, decision 7), including a chosen bug refused as the same
  input.
