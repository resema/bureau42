# Handoff: story runner-limit, Test step

## State

- 18 tests are in `crates/b42-wire/tests/agent.rs`, module `runner_limit`.
  All 18 fail for missing behaviour; the 10 older tests of that file pass.
- No stub and no production code. `crates/b42-runner/tests/budget.rs` was not
  created: `b42-runner` has no dev-dependency on the Codex adapter, and its
  manifest is outside the story paths. `b42-wire` reaches the adapter through
  `b42_agents::recorded_agent`.
- The `billed_per_token` test reads the `Debug` text of `Capabilities`, so it
  compiles before the field exists.
- Capability and limits:
  - `capabilities_say_codex_is_billed_per_token_and_claude_is_not`
  - `the_runner_branches_on_billed_per_token_and_not_on_the_name`
  - `with_claudes_window_full_a_codex_run_starts_and_a_claude_run_does_not`
  - `with_claudes_window_unread_a_codex_run_starts_and_reads_no_plan_usage`
  - `a_hit_usage_limit_holds_a_claude_run_and_no_codex_run`
  - `a_running_codex_run_is_estimated_and_holds_no_claude_run`
- Budget refusals:
  - `a_daily_budget_of_0_refuses_a_codex_run_and_holds_no_claude_run`
  - `a_monthly_budget_of_0_refuses_a_codex_run_though_the_day_has_room`
  - `a_missing_price_refuses_a_codex_run_and_holds_no_claude_run`
  - `a_codex_budget_is_judged_early_before_anything_is_cloned`
  - `a_codex_budget_is_judged_again_when_the_run_is_recorded`
  - `a_budget_refusal_is_a_wait_in_the_wiring_and_nothing_is_recorded`
- Cost:
  - `a_finished_codex_run_costs_its_tokens_at_the_price_read_at_the_start`
  - `a_killed_codex_run_keeps_its_estimate`
  - `a_killed_codex_run_that_reported_tokens_costs_them`
- Rules for both CLIs, and run mode:
  - `a_deploy_hold_holds_a_codex_run_that_claudes_full_window_does_not`
  - `the_same_input_rule_holds_a_codex_run_that_claudes_full_window_does_not`
  - `a_run_is_interactive_only_if_its_spec_asks_and_the_cli_can`

## Assumptions

- ASSUMPTION: a run that reported tokens and was then killed costs those
  tokens, as the spec's "a run that reported tokens" reads.
- ASSUMPTION: the budget refusal is judged before the clone ("judged early").
- ASSUMPTION: the budget refusal's text is exactly what `budget::judge`
  returns, with no prefix such as `waiting:`.
- ASSUMPTION: the acceptance demo's lane and pane scenarios are proven by the
  later stories (`story-gate`, `lanes-demo`, the board and cost stories).
- ASSUMPTION: whether a bug put first (F188) holds a billed run is left to
  `story-gate`; no test here pins it.

## Owner answers

none

## Next

- `Capabilities` needs `billed_per_token` in the Claude, Codex and fake
  adapters.
- The new `RunnerError` variant may have any name. The wiring in
  `crates/b42-wire/src/agent.rs` must map it to `PlanWindowHeld`.
- `budget::judge` takes its own lock and must run in the insert's
  transaction; the row needs `cost_usd` and `cost_estimated`.
- The Codex decoder's `input` is the uncached input and `cache_read` the cached
  input, which is what `Price::cost` takes.
- `codex-budget-build.md` has an open question on the expected spend (runs of
  the last 120 minutes). These tests seed history 400 days back, so they hold
  either way.
