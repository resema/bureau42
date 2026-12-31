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
- The code and tests are unchanged in this attempt. Only this handoff changed.
- **CI of this branch stays red until the branch contains `main`.** The two
  `bug229` tests find no price for `gpt-test` on the branch head. The price is
  on `main` (PR #337).
- CI does not merge `main` in for this branch: `ci.yml` skips the PR job for
  `story/**` and the push tests the head alone. The earlier handoff said CI of
  the PR would pick the price up. That was wrong.
- Run here on the branch head: 502 tests of the changed crates and their
  dependents, 500 passed, the two `bug229` tests failed, 1 skipped. The 18
  `runner_limit` tests are among the passed. `cargo fmt --check` and clippy on
  the five crates of the story are clean.
- Run in a throwaway clone with this branch (93ce40a) merged into `main`
  (b947e08): no conflicts, and all 485 tests of `b42`, `b42-wire` and
  `b42-runner` passed, 1 skipped. Nothing of that merge was committed here or
  pushed.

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
  refuses a Codex run' tested."
- A later note, known to this attempt only from the earlier handoff: revert
  that change, as the file is outside the story's paths, and take the price
  from `main` (PR #337). `bug229.rs` is left unchanged here, which also follows
  this step's rule on test files.

Inbox item 485:

```text
Question:
may `main` be merged into `story/190/runner-limit` (or the branch be rebased on it) before CI runs again? Without that, CI fails on the two `bug229` tests, and running this Build step again cannot fix it.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): yes; done by hand: 71a845c merges origin/main into story/190/runner-limit (no conflicts); bug229 tests pass.
```

## Next

- QUESTION: may `main` be merged into `story/190/runner-limit` (or the branch
  be rebased on it) before CI runs again? Without that, CI fails on the two
  `bug229` tests, and running this Build step again cannot fix it.
- A host that routes a step to Codex now needs a `model` in that route and a
  price for it. Without them the step waits.
- A budget refusal of a step that ran before costs one clone on each pass.
