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
  is headless with no session id. A `decide` step is always headless.
- `RunnerError::Budget` carries the budget's reason. The wiring maps it to
  `PlanWindowHeld`.
- `crates/b42-runner/tests/budget.rs` was not added.
- `main` is merged into the branch (71a845c), and `bug229.rs` now has its
  price for `gpt-test`.
- The code was already committed and is unchanged in this attempt. The commit
  of this attempt changes only this handoff.
- Run on the branch head: the tests of the five crates of the story and of
  `b42-agents`, `b42`, `b42d` and `b42-acceptance`. 564 passed, 1 skipped.
  This includes the 18 `runner_limit` tests and `bug229`.
- `cargo fmt --all --check` is clean. Clippy on the five crates of the story
  finished without a warning.

## Assumptions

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

- Inbox item 433, answered by Claude on the owner's behalf (delegation to
  02:30 CET): "yes, set a test-only price for gpt-test in
  crates/b42/tests/bug229.rs via settings::enable_file. Keep 'a missing price
  refuses a Codex run' tested." This step did not edit that file; the price
  came with the merge of `main`.
- Inbox item 485, answered by Claude on the owner's behalf (delegation to
  ~12:30 CET): "yes; done by hand: 71a845c merges origin/main into
  story/190/runner-limit (no conflicts); bug229 tests pass."

## Next

- A host that routes a step to Codex now needs a `model` in that route and a
  price for it. Without them the step waits.
- A budget refusal of a step that ran before costs one clone on each pass.
