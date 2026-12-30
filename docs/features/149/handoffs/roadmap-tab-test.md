# Handoff: Test of story `roadmap-tab` (#149)

## State

- New tests in `crates/b42-board/tests/roadmap_pane.rs`: the drawing's demo
  data, the roadmap (demo "the roadmap", from `demo::plan()` and from
  Postgres), no row without a feature, scrolling, no tree, the selected pane,
  `j`/`k`/`h`/`l`, the shared selection and the row in `plan_view`.
- New tests in `crates/b42-herdr/tests/herdr.rs`: the split tree of the Plan
  tab, and `b42 up` with an older Plan tab.
- Changed as listed in the story: the plurals test, the look test (panes, bound
  40), `layout_fresh_idempotent_and_restart` (with its module's pane list
  `ALL`) and the `sys33_up_on_a_workspace_without_a_board_…` test.
- `compose.rs` only got lines added.
- Full run: 17 of these tests fail (behaviour or stub body missing), the other
  1149 tests pass, 1 is skipped.
- Stubs (`todo!()` bodies only, lines added):
  - `crates/b42-board/src/plan.rs`: trait `Shared`, `PlanApp::with_shared`
  - `crates/b42-board/src/db.rs`: `load_selected`, `save_selected`
  - `crates/b42-board/src/selected_render.rs` (new): `Screen`, `frame_text`
  - `crates/b42-board/src/lib.rs`: `pub mod selected_render;`

## Assumptions

- ASSUMPTION: the panes share the selection through `plan::Shared` (a feature
  id). `main.rs` implements it with `db::load_selected` and
  `db::save_selected`. A key writes at once; the other pane sees it through
  `Pane::sync` after 250 ms. If `sync` returns true, the pane takes the same
  view again by `set_data` and keeps the selection.
- ASSUMPTION: `Pane::letters` of `PlanApp` holds `h` and `l`, and they reach
  `PlanApp::key` as `Key::Char`; `j`/`k` stay `Key::Down`/`Key::Up`.
- ASSUMPTION: with nothing stored, `demo::plan()` has F20 selected, as the
  drawing does.
- ASSUMPTION: `h`/`l` go to the neighbour column in the same row, `j`/`k` to
  the card below or above in the same column, also across rows. Only moves with
  one possible target are tested.
- ASSUMPTION: the roadmap has one header line with `done`, `now`, `next` and
  `later`. A card begins at most one cell left of its column's word, and its
  lines are not split by a blank line. The milestone name is in the first
  column, on the first line of its row.
- ASSUMPTION: words and marks are the drawing's: `1 ·` before the ref for the
  place, `building`, `1 of 4`, `waits for you`, `parked`, `■ ● ○ ·` before the
  story names, the day as `23 Dec`, and the hint `j/k h/l select`.
- ASSUMPTION: a card and a story name hold `F<n>` and `F<n>.<k>`, with or
  without the repository name before it.
- ASSUMPTION: the selected card differs from the others by its background.
- ASSUMPTION: the first text line of the selected pane holds ref, title,
  column and milestone.
- ASSUMPTION: `b42 up` closes the old `plan` and `plan-chat` panes with
  `pane close`; how the new panes are made is left to Build.

## Owner answers

none

## Next

- Build may replace the stub bodies; the signatures are what the tests call.
- Not covered by a test, as `crates/b42/tests` is not a story path: the command
  `b42 plan-selected` (with `--demo`) and the writer in `main.rs`. Both are
  still to build. The tests only check that the layout types that command.
- `db.rs` says at its top that nothing there writes; `save_selected` does.
- The look reference `plan-tab.png` and `look-test.md` are left to Build (scale
  `plan-roadmap.png` if there is no browser, and say so).
- The unit tests in `plan.rs`, `tui.rs` and `layout.rs` pin the old tree and
  two plan panes; Build replaces them.
