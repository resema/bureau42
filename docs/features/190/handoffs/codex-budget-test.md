# Handoff: story codex-budget, Test step

## State

- `crates/b42-store/tests/budget.rs` holds 19 tests (`codex_budget_*`) for the
  story's rules. All fail on `todo!()`; the other `b42-store` tests pass.
- Stubs, for the tests to compile:
  - `crates/b42-store/src/budget.rs` (new): `Price` and `Price::cost`,
    `Judgment` and `judge`.
  - `crates/b42-store/src/lib.rs`: `pub mod budget;`.
- No settings stub and no new test in `tests/settings.rs`: the tests reach the
  keys through `budget::judge`, with a settings file of their own.

## Assumptions

- ASSUMPTION: the interface is
  `judge(&mut PgConnection, step, Option<&str>) -> Result<Judgment>`, with
  `Judgment::Start { price, expected_usd }` or `Judgment::Wait(String)`, and
  `Price::cost(uncached_input, cached_input, output)` with `u64` token counts,
  `cached_input` not part of `uncached_input`.
- ASSUMPTION: the in-flight expected spend is the `cost_usd` of the running
  rows, as inserted (arc42 06 and 08), whatever their step.
- ASSUMPTION: the reason for a missing price holds the word "price" and the
  model's name; the one for a missing model holds "model". A budget reason
  names only the budget that is full when the other has room.
- ASSUMPTION: invalid are a negative or `nan` budget, a budget as text, an
  unknown key, a price entry without all three figures or with an unknown one,
  and a negative price. The spec does not name the negative price. The error
  names the file.
- ASSUMPTION: an invalid Codex key also makes `usage::guard` fail, so that no
  Claude run starts either (`system.md`, Feature 190).
- ASSUMPTION: "the same admission lock" is the advisory lock that
  `usage::guard` takes (`<schema>:plan-window`), held to the transaction's end.
- ASSUMPTION: the host's time zone is `heartbeat::local_zone()`, so `TZ` sets
  it.

## Owner answers

- Owner, 2026-12-27 (issue #190, as recorded in `feature.md`): a monthly and a
  daily Codex budget, both keys optional, a run needs room in both; $10 a month
  without the monthly key.

## Next

- `Settings` in `settings.rs` refuses unknown keys: add the two budget keys and
  `codex_price` there, and validate them in the parse that every reader of the
  file goes through, or `usage::guard` will not fail on an invalid one.
- A price model name can hold a dot (`[codex_price."gpt-test.1"]`).
- The tests set `TZ`, to a zone where it is about noon or to `Asia/Tokyo`. Read
  the zone at each call; do not cache it.
- The tests take "in flight" from `usage::IN_FLIGHT_MINUTES` (120).
- The stubs' unused-variable warnings go away with the code.
