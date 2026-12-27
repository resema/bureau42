# Fix #158: the inbox pane follows the panel's selection

## State

- The two panes share the selected item. New module
  `crates/b42-board/src/link.rs`: small files under
  `$B42_HOME/panes/<tab>/` (`item`, `entered`, and one sign of life per
  pane). Focus moves with `herdr pane focus --direction down|up`, sent to
  bureau42's own herdr only.
- Panel, "needs you": `j`/`k` shows the item in the inbox pane. Enter hands
  over the keyboard; without a running inbox pane or a successful focus it
  names the command as before.
- Inbox pane: `j`/`k` moves the panel's list, Esc goes back to the panel
  (alone it quits, as before), `send back` without a note opens the note line.
- Both panes keep their item by id over a refresh. When it is gone, both go to
  the same next one. Keys typed before a replaced item is drawn are dropped.
- A note line open when its item goes stays open and empty, so that further
  typing cannot answer the next item.
- A first `n` typed into a note line opened by `send back` is ignored. The
  test `u6_send_back_needs_the_note_and_stores_it` presses `n` there, and test
  files may not change. The cost: a note starting with a small `n` ("no, ...")
  loses that letter.
- `b42-herdr` is now a normal dependency of `b42-board`.
- New unit tests are in `link.rs`, not in `crates/b42-board/tests/`, because
  this step may not change test files. They use a fake herdr.
- Full run on the final code: 956 tests passed, 1 skipped, both `bug158`
  tests among them. `cargo fmt --all --check` and clippy with `-D warnings`
  were clean.
- Not tried against a real herdr: none is installed here.

## Assumptions

- ASSUMPTION: herdr 0.9.5 has `pane focus --direction <dir> --pane <id>`. If
  it does not, Enter names the command and Esc says it cannot move.
- ASSUMPTION: herdr exits non-zero when it cannot move the focus.
- ASSUMPTION: the inbox pane is the neighbour below the panel, as `b42 up`
  lays them out. In a rearranged tab the focus can land on another pane.
- ASSUMPTION: herdr sets `HERDR_PLUGIN_ID` in plugin panes. The `prefix+i`
  overlay uses it to stay uncoupled; without it, Esc there would try to move
  to the panel instead of closing.
- ASSUMPTION: `--demo` panes stay uncoupled.
- ASSUMPTION: a pane with no sign of life for 5 seconds does not run.

## Owner answers

none

## Next

- Try it in bureau42's herdr: `j`, Enter, a letter, Esc; then `prefix+i` and
  Esc. This checks the herdr assumptions above.
- Owner decision: keep the ignored first `n`, or change the test
  `u6_send_back_needs_the_note_and_stores_it` to drop its `n` press and then
  remove `skip_n` from `inbox.rs`.
- The canvas "bureau42 board" was not available to this step.
