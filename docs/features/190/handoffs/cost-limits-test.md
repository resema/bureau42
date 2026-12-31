# Handoff: story cost-limits, Test step

## State

- Tests are in `crates/b42-board/tests/cost.rs`. No stub and no production
  code. `tests/db.rs` is unchanged.
- Changed: `sys45_the_cost_line_has_today_the_window_and_the_runs_in_flight`.
- New, all named `sys127_*`: both limits against their budgets; no daily
  budget; used-up day; used-up month; full Claude window; a Codex and a Claude
  run going on together; CLI names and estimated dollars; pu without Codex
  dollars.
- All 9 fail now, each on the missing Codex part or CLI name. The other tests
  of `b42-board` pass. `cargo clippy -p b42-board --all-targets` passes.
- In the run of `b42-board`, `b42` and `b42-acceptance`, tests of
  `b42-acceptance` `f141` (timeouts) and `f149` (failures) also failed. The
  change is only in a test file of `b42-board`, which that crate does not
  compile. Their cause was not looked into.

## Assumptions

- ASSUMPTION: the Codex part is exactly
  `codex month $S of $B · today $S of $B`, with two decimals. Without a daily
  budget it ends `today $S`.
- ASSUMPTION: in the line it stands between `running now X pu` and `4 data ›`,
  with three spaces on each side, as between the other parts.
- ASSUMPTION: the pane shows the same text on one line at width 120, between
  `plan window · 5 h` and `today by kind`.
- ASSUMPTION: a used-up budget is marked by `(runs wait)`, one space after its
  figure. It is used up when spend reaches it (0 of $0 too). When both are
  used up, the form is not tested.
- ASSUMPTION: no test says how runs in flight that only reserve a budget (spend
  still below it) are marked.
- ASSUMPTION: spend is as `b42_store::budget` defines it: calendar day and
  month of the host, failed and estimated runs included, a run in flight not.
- ASSUMPTION: a run's row in the list names its CLI as `codex` or `claude` (the
  `agent` column). A Codex row shows `$0.42`, or `~$0.42` when estimated (also
  while running). A Claude row has no `~`.
- ASSUMPTION: the tests write a settings file, name it in `B42_CONFIG` and call
  `b42_store::settings::enable_file`. The loaders must read it at each load.

## Owner answers

- Owner, 2026-12-27 (issue #190, as recorded in `feature.md`): a monthly and a
  daily Codex budget, both optional; $10 a month without the monthly key.

## Next

- QUESTION: may story `cost-limits` also change
  `crates/b42-store/src/settings.rs` (and `budget.rs`)? The budgets are read by
  `settings::codex`, which is `pub(crate)`, and the $10 default and the spend
  query are private in `budget.rs`. `b42-board` has no `toml` dependency and
  its `Cargo.toml` is not in the story paths either. Recommended: add both
  files to the paths and give `b42-store` one public read of spend and budgets.
- Without that, Build would have to parse the settings file by hand in
  `b42-board` and copy the spend rule.
- The line loaded by `load_cost_line` and the pane must show the same text, so
  one formatter for both is the simple way.
- The `$` column of the run list is 7 wide, enough for `~$1.50`. A wider figure
  such as `~$12.50` fills it.
- `--demo` data carry no Codex figures, so nothing of Codex is drawn there.
