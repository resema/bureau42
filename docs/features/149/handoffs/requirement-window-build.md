# Handoff: Build of story `requirement-window` (#149)

## State

- The selected pane lists the StR and SYS of the feature, or `none yet`.
- `tab`, `enter` and `esc` work in both panes and go through
  `plan_view.link` and `plan_view.open_window`. `PlanSelection` in `main.rs`
  implements both `Shared` methods.
- The `roadmap` pane draws the window over the dimmed roadmap.
- `load_plan` also brings every requirement a feature fulfils and every one
  linked from those, each read with `requirements::read`.
- `demo::plan()` holds StR-2 and SYS-20 to SYS-22.
- `tui.rs` needed no change. No `todo!()` of the Test step is left.
- `cargo nextest run --workspace --profile ci`: 1224 passed, 3 skipped.
  `cargo clippy` with `-D warnings` is clean, and the code is formatted.
- Not tried by hand: the two real panes under herdr. No test reaches
  `main.rs`.

## Assumptions

- ASSUMPTION: a long text scrolls with `j`/`k` in the `roadmap` pane only. The
  scroll position is not shared, so in the selected pane `j`/`k` do nothing
  while a window is open.
- ASSUMPTION: while a window is open `h`/`l` do nothing. The planning keys
  work as before.
- ASSUMPTION: selecting another feature closes the window and drops the focus.
- ASSUMPTION: a linked or listed id without a copy in Postgres is not shown.
- ASSUMPTION: when the links of one kind do not fit on their line, the line
  starts late enough to show the link in focus and marks the cut with `…`.
- ASSUMPTION: in the window, the lines of a paragraph are joined and wrapped
  anew. Blank lines, list items and table rows start a new line. Other
  Markdown is shown as written.
- ASSUMPTION: a story whose feature is not on the roadmap (dropped) shows its
  plan id in place of its title.
- ASSUMPTION: a requirement without a story shows `no story yet` under
  `built by`, also while its status reads `proposed`.
- ASSUMPTION: the demo data holds no requirements for F12 and F21, although
  the drawing's source has some.

## Owner answers

none

## Next

- Cost to watch: `requirements::read` loads all requirement rows of the
  repository for each id, and `load_plan` runs every 2 seconds in both panes.
  With many fulfilled requirements this gets slow. A bulk read in
  `b42-feature` (outside this story's paths) would fix it.
- The actions of the selected pane now start two lines lower. In a pane lower
  than 12 lines, fewer of them fit.
