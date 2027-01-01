# Reproduce handoff, bug #386

## State

I added three failing tests, one for each expected behaviour, and fixed
nothing.

- `crates/b42d/tests/bug386.rs`,
  `issue386_an_unpriced_codex_step_shows_at_the_start`: `[agent.steps.test]`
  says `codex` with no model and no price. The daemon keeps running and raises
  no Inbox item. The test accepts either a refused start or one item, naming
  the step and the missing key.
- `crates/b42/tests/bug386.rs`,
  `issue386_a_story_the_budget_refuses_holds_no_slot`: cap 1, stories `a` and
  `b` are `ready`, every run of `a` is refused. Over three passes only `a` is
  ticked.
- Same file, `issue386_stuck_names_the_budgets_reason`: one refused story, two
  days old. `b42 stuck` lists nothing.

I ran the tests of `b42` and `b42d`: 290 run, 287 passed, and only these three
failed. `cargo fmt --all --check` is clean, and so is clippy on the tests of
both crates.

One difference from the issue's wording: in the code a refused story stays
`ready` and its task ends, which frees the slot. The next pass gives the slot
to the oldest `ready` story again, which is the refused one
(`crates/b42-feature/src/sched.rs`). The younger stories starve all the same.

## Assumptions

- ASSUMPTION: a budget refusal reaches the scheduler as `PlanWindowHeld` with
  the budget's text, as `crates/b42-wire/src/agent.rs` passes it on today. The
  two tests in `b42` play it that way with a fake stepper.
- ASSUMPTION: `b42 stuck` shows the reason in the line of the story, with its
  reference (`demo F3.1`) and the budget's text word for word. The test looks
  after two days, so it does not say how soon the line must appear.
- ASSUMPTION: for the daemon, naming the step means the text contains `test`,
  and naming the key means it contains `model` or `codex_price`.
- ASSUMPTION: reading `[agent]` again without a restart is not part of this
  bug. The issue mentions it but does not list it under `## Expected`.

## Owner answers

none

## Next

Notes for the Fix step:

- The tests in `b42` fake the refusal. If the fix gives a budget refusal its
  own error type, the scheduler must still handle `PlanWindowHeld` as these
  tests send it, since the Fix step may not change them.
- `budget::judge` also refuses when a daily or monthly budget has no room. The
  slot and `stuck` behaviour should hold for those reasons too; no test covers
  them.
- A Codex step with a model that has no `codex_price` entry is the same
  configuration error. The daemon test covers only the missing model.
