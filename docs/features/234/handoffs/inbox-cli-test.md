# Handoff: story `inbox-cli` of feature #234, Test

## State

- Added `crates/b42-inbox/tests/pause.rs` with eight tests of the pause above
  the items (SYS-175). They go through `cli::execute` on a `TestSchema`:
  - `list`: with items, and with no item and no note;
  - `batch`: with items (not counted), and with no item;
  - `tui --render-once`: with items, with no item, and a long note cut;
  - `list --json`: the same while paused, with and without items.
- No stubs and no other code changed.
- All eight fail today because no view shows the pause.

## Assumptions

- ASSUMPTION: the line contains `paused since <time>: <note>`, or `no note`.
  Words before it, such as `bureau42 is `, are free.
- ASSUMPTION: in `list` the line is the first line and the items follow with
  no blank line between.
- ASSUMPTION: in `batch` the line may stand above or below `# Inbox: N open`,
  but above the first `## ` group. Blank lines around it are free.
- ASSUMPTION: in the pane the line is above the first item or above
  `Nothing needs you.`. The items stay on adjacent rows.
- ASSUMPTION: a long note is cut at the pane's width, not wrapped. A closing
  `…` is free. `list` and `batch` are not tested with a long note.

## Owner answers

none

## Next

- `b42_store::pause::current` gives `since` in the host's time zone, and
  `reason()` gives the note or `no note`. `b42-inbox` already depends on
  `b42-store`.
- `render::batch`, `tui::frame_text` and `State::new` keep their signatures.
  The tests do not call them directly.
- The interactive `tui::run` has no test. It needs the line too, also after it
  reloads the items.
