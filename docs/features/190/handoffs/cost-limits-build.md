# Handoff: story cost-limits, Build step

## State

- `b42 cost --line` and the cost pane show the Codex spend of this month and
  of today against the budgets, and mark a used-up budget `(runs wait)`. The
  pane draws the line under Claude's window, in red when a budget is used up.
- The run list has a `cli` column, and a Codex run shows its dollars, with `~`
  when estimated. The `$` column is one wider when the CLI is shown.
- `--demo` data have neither Codex figures nor a CLI, so they draw as before.
- `cost::line` keeps its three arguments, because `tests/bug233.rs` calls it.
  The Codex part comes from the new `cost::line_with_codex`.
- `tests/db.rs` is unchanged.
- The tests of `b42-board`, `b42` and `b42-acceptance` passed (454 of 454)
  after `cargo build --workspace`. Clippy passed on the same three crates.

## Assumptions

- ASSUMPTION: a budget is marked when the spend alone reaches it. What runs in
  flight reserve is not counted, so a Codex run can already wait while no
  budget is marked. A test with room left in the day, but a run in flight
  above it, asks for no mark.
- ASSUMPTION: when both budgets are used up, both are marked.
- ASSUMPTION: the settings file is found by the rule of
  `b42_store::settings::enable`, in `crates/b42-board/src/db.rs`. Unlike
  `b42_store`, the board reads it even in a program that did not call
  `enable`. `b42` does call it.
- ASSUMPTION: the two budget keys are top-level numbers written `key = value`
  on one line. `b42_store` checks the whole file first.
- ASSUMPTION: the spend rule and the $10 default are copies of those in
  `b42_store::budget`. A change there must be made in `db.rs` too.

## Owner answers

- Owner, 2026-12-27 (issue #190, as recorded in `feature.md`): a monthly and a
  daily Codex budget, both optional; $10 a month without the monthly key.

## Next

- QUESTION: should a follow-up give `b42-store` one public read of the Codex
  spend and budgets, and remove the copy in `b42-board`? Recommended: yes. The
  story paths did not allow it, and two copies can drift apart.
