# Reproduce #158: the inbox pane does not follow the panel's selection

## State

- Added two failing tests. No product code and no manifest changed.
  - `crates/b42/tests/inbox_follows.rs`,
    `bug158_moving_in_the_panel_shows_that_item_in_the_inbox_pane`: runs
    `b42 board` and `b42 inbox` as two processes, each in its own
    pseudo-terminal, with a fake herdr, a temp `HOME` and `B42_HOME`, and a
    private schema. `j` in the panel; after 1 s the inbox pane still shows
    the first item (expected 1).
  - `crates/b42-board/tests/inbox.rs`,
    `bug158_send_back_without_a_note_opens_the_note_line`: `s` without a
    note stores nothing, but no note line opens (expected 5).
- Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`,
  after `b42-postgres`): 949 tests, 947 passed, these 2 failed, 1 skipped.
- `cargo fmt --all --check` was clean, and so was clippy on `b42` tests.
- The harness was probed once with temporary lines, then removed: `j` in an
  inbox pane moved it to the second item, and the panel received `j` and
  Enter. So the first test can see a pane change.
- No test yet for: Enter moving the focus (expected 2), `j`/`k` and Esc in the
  inbox pane moving the panel's list (3), Enter never answering (4), an item
  answered or gone under the selection, and an answer going only to the item
  shown.

## Assumptions

- ASSUMPTION: the two panes can find their shared selection from what both
  get in the test: `B42_HOME`, the database, `HERDR_SOCKET_PATH`,
  `HERDR_WORKSPACE_ID`, `HERDR_TAB_ID` and their own `HERDR_PANE_ID`.
- ASSUMPTION: "within a second" is measured from the key press in the panel
  to the text on the inbox pane's screen.
- ASSUMPTION: the pane meant by "the inbox pane" is `b42 inbox` (`InboxPane`),
  which the board tab starts.

## Owner answers

none

## Next

- The fake herdr prints `{}` and succeeds for every call. A fix that shares
  the selection through herdr itself, or through a variable that the layout
  sets when it starts the panes, needs the test's fake or environment
  extended. Keep the assertion.
- An existing test conflicts with expected 5:
  `u6_send_back_needs_the_note_and_stores_it` presses `n` after `s`. Once `s`
  opens the note line, that `n` is typed into the note and the stored note is
  wrong. The fix has to drop that key press.
- Two existing tests also ask for the text `needs a note` after `s` (that one
  and `send_back_without_a_note_is_refused_and_keeps_the_item` in
  `inbox.rs`). Keep the message, or change them with it.
- Issue and code disagree on a name: the issue's "Keep" lists
  `b42 inbox tui` as a pane working alone. In the code that is the separate
  TUI of `b42-inbox`; the pane of this bug is `b42 inbox`.
- The two processes share nothing today: `App` (`model.rs`) and `InboxPane`
  (`inbox.rs`) each keep their own selection, and `Key::Enter` only sets the
  footer message.
- The first test was run on Linux only. It uses `openpty`, which macOS has
  too.
- The canvas "bureau42 board" was not available to this step.
