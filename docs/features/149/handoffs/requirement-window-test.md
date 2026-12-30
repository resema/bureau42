# Handoff: Test of story `requirement-window` (#149)

## State

- 16 tests in `crates/b42-board/tests/requirement_window.rs`. The workspace
  run had 1224 tests: 1208 passed, 3 skipped, and these 16 failed.
- They fail on missing lists and windows, or on a stub's `todo!()`.
- Stubs:
  - `crates/b42-board/src/plan.rs`: `Shared::window` and
    `Shared::set_window`, as default methods.
  - `crates/b42-board/src/db.rs`: `load_window` and `save_window`.
- Of the acceptance demo, only "a requirement's window" is new here. The
  other scenarios belong to earlier stories and got no new test.
- No test reaches `crates/b42/src/main.rs`.

## Assumptions

- ASSUMPTION: the two strings of `Shared::window` are `plan_view.link` and
  `open_window`. Their content is free; only `None` for a closed window is
  asserted.
- ASSUMPTION: the first `tab` focuses the first link, in the selected pane
  and in a newly opened window. After the last link comes the first.
- ASSUMPTION: links are in the order shown: StR, then SYS, by number.
- ASSUMPTION: the focused link differs in colour or modifier from its look
  without focus.
- ASSUMPTION: `j`/`k` (`Key::Down`, `Key::Up`) scroll an open window and
  leave the selected feature as it is.
- ASSUMPTION: `esc` without a window quits, also if a link still has focus.
- ASSUMPTION: the window uses the drawing's words: `stakeholder requirement`,
  `system requirement`, `system requirements that serve it`,
  `serves the stakeholder requirement`, `built by`, `esc close`,
  `<mark> F20.1 <title> · <state>` and
  `from F20 <feature title> · <file>`.
- ASSUMPTION: the status is `fulfilled`, `not yet fulfilled · k of n stories
  shipped`, `proposed` or `no story yet`.
- ASSUMPTION: the selected pane has one line starting `stakeholder` and one
  starting `system`; the three SYS of the drawing fit on it at 105 columns.
- ASSUMPTION: `demo::plan()` holds the drawing's StR-2 and SYS-20 to SYS-22.
- ASSUMPTION: a control character is dropped; the printable characters
  around it stay.

## Owner answers

none

## Next

- Replace the `todo!()` bodies of `Shared::window` and `set_window` with
  harmless defaults and keep them defaults: the `Row` of `plan_keys.rs` and
  of `roadmap_pane.rs` does not implement them.
- `PlanSelection` in `main.rs` must implement both with `load_window` and
  `save_window`. No test would notice if it did not.
- `save_window` must also work when `plan_view` has no row yet, and must not
  change the selected feature.
- `PlanApp` is given no pool, so `load_plan` has to bring the requirements,
  also linked ones the feature does not list (test with SYS-30).
- `requirements::read` gives text, links, stories and status. It gives no
  story titles.
- Without a shared row (`--demo`) the keys must still work.
- The existing actions move down to make room for the two new lines.
