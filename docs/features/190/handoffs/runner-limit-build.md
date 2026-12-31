# Handoff: story runner-limit, Build step

## State

- `Capabilities` has `billed_per_token`: Codex true, Claude and the fake
  false. The runner branches on it only.
- A billed run asks `budget::judge`, early and again in the insert's
  transaction. It reads no plan usage, window or usage limit. The deploy hold,
  the bug put first and the same-input rule hold it as before.
- It is inserted with the expected spend in `cost_usd`, marked estimated. A
  run that reported tokens gets tokens times the price read at the start, also
  when it breaks off with an infra error. Else the estimate stays.
- A run is interactive only when the spec asks and the CLI can. Otherwise it
  is headless with no session id.
- `RunnerError::Budget` carries the budget's reason. The wiring maps it to
  `PlanWindowHeld`.
- `crates/b42-runner/tests/budget.rs` was not added.
- `crates/b42/tests/bug229.rs` is unchanged on this branch, as the owner's note
  asks. Nothing had to be reverted in this clone.
- The code is unchanged in this attempt.
- On this branch alone, two `bug229` tests still fail for lack of a price for
  `gpt-test`. According to the owner's note, main now sets one (PR #337), and
  CI of the PR picks it up.
- Checked in a throwaway copy of the repository, with a zero price for
  `gpt-test` added to its `bug229.rs`: the 3 `bug229` and 18 `runner_limit`
  tests passed (21 of 21).
- Earlier attempt, same code: 502 tests of the changed crates and their
  dependents ran, 500 passed, those two failed, 1 skipped.

## Assumptions

- ASSUMPTION: the change of PR #337 is like the one tried in the copy. It is
  not in this clone, so it was not run here.
- ASSUMPTION: an empty model (a Codex route that names none) is passed to the
  budget as no model, so the run is refused.
- ASSUMPTION: the same-input refusal comes before the budget's. So the early
  budget refusal applies only when the step has no run yet for this owner.
  Else the runner clones, and the second judgment refuses. The test
  `the_same_input_rule_holds_a_codex_run_that_claudes_full_window_does_not`
  needs this, as its first run uses up the default monthly budget.
- ASSUMPTION: "reported tokens" means a total above 0.
- ASSUMPTION: cache writes are priced as uncached input. Codex reports none.
- ASSUMPTION: a bug put first (F188) holds a billed run too, as it did before.
- ASSUMPTION: an interactive run needs only the `interactive` capability.

## Owner answers

- Note by Claude on the owner's behalf (delegation to 02:30 CET): revert the
  change to `crates/b42/tests/bug229.rs`, as it is outside the story's paths.
  The price for `gpt-test` comes from main (PR #337, a zero price set in that
  test), which CI of this PR picks up. The yes to inbox item 433 was wrong
  about where.
- Inbox item 433 asked whether `bug229.rs` may be changed to set that price.
  The note above replaces its answer as to where. It said to keep "a missing
  price refuses a Codex run" tested; the `runner_limit` tests still do.

## Next

- CI must run on this branch merged with a main that has PR #337. Without it,
  the two `bug229` tests fail.
- A host that routes a step to Codex now needs a `model` in that route and a
  price for it. Without them the step waits.
- A budget refusal of a step that ran before costs one clone on each pass.
