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
- Run for the changed crates and their dependents: 500 tests passed, 2 failed,
  1 skipped. The 18 `runner_limit` tests are not among the failures. Clippy
  passed on the changed crates. `cargo fmt` ran after the tests.
- **CI will be red.** These two tests in `crates/b42/tests/bug229.rs` fail:
  - `bug229_the_run_row_names_the_agent_and_model_it_was_routed_to`
  - `bug229_step_follow_renders_with_the_adapter_of_the_runs_agent`
- Both run Codex with model `gpt-test` and no price in any settings file. They
  now get "the settings file has no price for the Codex model". The spec asks
  for that refusal. The file is outside the story paths, so it is unchanged.
- `crates/b42-runner/tests/budget.rs` was not added.
- Second attempt, after CI rejected the first: the code is unchanged. The same
  crates were run again with `--no-fail-fast`: 502 run, 500 passed, only the
  two tests above failed, 1 skipped. CI stopped at its first failures, so it
  had not run all of them.
- No change inside the story paths makes these two tests pass and keeps the
  refusal of a missing price. A default price or a special case for `gpt-test`
  would break that rule, so neither was added.
- Retry under the owner's note: the red CI output was read first. It shows the
  same two `bug229` failures and the same error. The code is unchanged. Only
  `bug229` and the `runner_limit` tests were run again: 21 run, 19 passed, the
  two above failed.
- **CI will be red again, so this goes to the owner now.** F190.3, the cost
  cap, waits on the question below.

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
- Note given by Claude on the owner's behalf (delegation to 02:30 CET): one
  retry, read the red CI first, raise it if it fails again. The owner wants the
  cost cap (F190.3). The note does not allow a change to `bug229.rs`.

Inbox item 433:

```text
Question:
may `crates/b42/tests/bug229.rs` be changed to set a price for `gpt-test`? It needs `b42_store::settings::enable_file` with a `[codex_price."gpt-test"]` table. Without that, this story cannot pass CI and keep "a missing price refuses a Codex run". Running this step again cannot fix it.

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): yes, set a test-only price for gpt-test in crates/b42/tests/bug229.rs via settings::enable_file. Keep 'a missing price refuses a Codex run' tested.
```

## Next

- QUESTION: may `crates/b42/tests/bug229.rs` be changed to set a price for
  `gpt-test`? It needs `b42_store::settings::enable_file` with a
  `[codex_price."gpt-test"]` table. Without that, this story cannot pass CI
  and keep "a missing price refuses a Codex run". Running this step again
  cannot fix it.
- The change for `bug229.rs`, not tried here: in `run_on_codex`, write that
  table with `input`, `cached_input` and `output` to a file in a temp dir and
  pass it to `enable_file` before `run_step`. The file must still exist when
  `run_step` reads it, and only the first `enable_file` of a process counts.
- A host that routes a step to Codex now needs a `model` in that route and a
  price for it. Without them the step waits.
- A budget refusal of a step that ran before costs one clone on each pass.
