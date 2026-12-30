# Test hold of #188: handoff

## State

- Added 12 failing tests, no stubs and no production code.
  - `crates/b42-runner/tests/first_bug.rs` (new, 10 tests): the real
    `run_step` with a fake container runtime on a TestSchema.
  - `crates/b42-wire/tests/agent.rs`: the refusal is `PlanWindowHeld`, with
    no run row and no Inbox item.
  - `crates/b42-feature/tests/sched.rs`: no story takes a slot while the
    choice holds, also a `building` one that waits for Build.
- `cargo nextest run --workspace --profile ci`: 1264 run, 1252 passed, the
  12 new ones failed, 3 skipped. No existing test was changed.
- The arc42 08 text change is not made. It needs no test and is left to
  Build.

## Assumptions

- ASSUMPTION: the runner's refusal is a `RunnerError`. The tests do not name
  its new variant or its words, so Build chooses them.
- ASSUMPTION: a chosen bug refused by the window, a deploy hold or a usage
  limit gets the same `RunnerError` as without a choice.
- ASSUMPTION: the choice in another repository also stops story slots, as
  there is one choice over all repositories.
- ASSUMPTION: the feature's acceptance demo is not proven here. Its start
  through the daemon and the board belongs to later stories.

## Owner answers

- Owner, 2026-12-27 (from the story): a deploy hold also holds new merges;
  only the bug put first, the plan window and the usage limit leave the
  merge queue alone. This is the text change below.

## Next

- Correct the last sentences of arc42 08 "Holds on new runs" as the story
  says. The text there now also names a pause (ADR-0073), which holds new
  queue entries too; keep that true.
- The hold check must come before `workspace::prepare`: one test gives a
  remote that cannot be cloned and expects the refusal.
- It must run again in the reservation transaction: one test makes the
  choice after the clone, while the reservation waits for the plan window's
  lock.
- The delete must be in the reservation transaction: one test makes the
  delete fail with a trigger and expects no run row.
- A refusal for the choice must not delete it.
- `agent.rs` matches `RunnerError` exhaustively, so a new variant needs its
  arm there.
- `Slots::take` in `sched.rs` is where the scheduler test expects the hold.
