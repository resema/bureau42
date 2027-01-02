# Handoff: Test of story `limits`, feature #230

## State

- New tests, and no stubs or production code:
  - `crates/b42-runner/tests/usage_per_agent.rs`: 9 tests.
  - `crates/b42-store/tests/usage_per_agent.rs`: 2 tests.
- All 11 fail today. The other 310 tests of `b42-store` and `b42-runner` pass
  (2 skipped). Clippy with `-D warnings` passes on both crates' tests.
- The tests use only signatures that exist. Readings of another agent come in
  through `plan_usage::refresh` (inside `run_step_with_window`) and through
  `record_reading` with a run id.
- Of the feature's demo, this story covers the limits part of "a CLI with fewer
  capabilities still runs": no plan window, money budget applies.
- Not tested:
  - `b42d` reading every routed adapter: it is a binary with no test path in
    this story, and only Claude's adapter has a usage query that is not billed.
  - `plan_agent()` being gone.
  - The bug put first (F188) asking the routed agent: the gate and the wire
    tests are outside the story paths.
  - A budget or price under a third agent id (see the question below).

## Assumptions

- ASSUMPTION: a reading recorded with a run id belongs to that run's agent.
  `rate_limits.rs` calls `record_reading` so and is outside the story paths.
- ASSUMPTION: readings with no agent named, as `seed_usage_reading` and
  `record_reading(pool, None, ..)` write them, are Claude's.
- ASSUMPTION: `plan_window(pool, ..)` and `limit_hold(pool)` stay Claude's, and
  their results have `agent` with `claude` in its `Debug` text. The tests do not
  fix the field's type, nor what the `PlanWindow` constructors put in it.
- ASSUMPTION: a reported limit refuses the next run of an agent with
  `RunnerError::UsageLimit`, also for a billed one and one without readings.
- ASSUMPTION: the hold of an agent without a window is still read from its run's
  `limit_reset_at` and `ended_at`; the tests move both back in time.
- ASSUMPTION: "reasons name the agent" means its id, in any letter case, and no
  `claude` in a reason of another agent.
- ASSUMPTION: an agent with readings shows its share and "expected" in the
  refusal as Claude does (`90 %`, `50 %`), and an unread one says "cannot be
  read" with the query's own error.
- ASSUMPTION: the fake adapters use the ids `codex` (neither billed nor read)
  and `kimi` (billed), as the settings file takes budget keys of these two only.
- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests here,
  as the set cargo home is not writable.

## Owner answers

Inbox item 736:

```text
Question:
`settings.rs` is outside the story paths and refuses unknown keys (`deny_unknown_fields`), so `<id>_monthly_budget_usd` or `<id>_price` of a third billed CLI makes `usage_limit()` and the other readers fail. The spec keys budgets by agent id. May a story change `settings.rs` for this?

Answer:
Claude on the owner's behalf: yes, the limits story may change crates/b42-store/src/settings.rs (and crates/b42-store/tests/settings.rs) for this. Accept <id>_monthly_budget_usd, <id>_daily_budget_usd and <id>_price for any configured agent id. Keep deny_unknown_fields for every other unknown key, so a typo still fails. The codex_* and kimi_* keys keep their names and meaning: the owner's config.toml must read the same as today. No budget value or default changes.
```

## Next

- The tests run a shell script as the usage query of a fake adapter, so
  `refresh` has to read per agent, also while Claude's reading is current.
- A fresh `plan_usage_readings` row of one agent must not end another's hold or
  make another's read not due.
- `rate_limits.rs` and the wire tests are outside the story paths. Keep the
  text "Claude's usage limit was hit" for Claude.
- `cost.rs` builds a `LimitHold` literal in its unit tests; it needs `agent`.
- `gate.rs` and `budget.rs` are outside the story paths. The scheduler's gate
  will therefore likely not see a billed agent's reported limit; the runner
  still refuses the run and the lane waits.
- QUESTION: `settings.rs` is outside the story paths and refuses unknown keys
  (`deny_unknown_fields`), so `<id>_monthly_budget_usd` or `<id>_price` of a
  third billed CLI makes `usage_limit()` and the other readers fail. The spec
  keys budgets by agent id. May a story change `settings.rs` for this?
