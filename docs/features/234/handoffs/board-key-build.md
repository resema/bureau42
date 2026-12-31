# Handoff: story board-key of feature #234, Build step

## State

- `p` on the board opens a prompt in the footer hint row: `pause, note: …`,
  or `resume? enter yes · esc no` when the board shows a pause. `enter` does
  it, `esc` drops it, Backspace deletes in the note. A long note shows its end.
- `b42 board` gets its writer in `main.rs`; it calls `pause_from_board` and
  `resume_from_board`, which record via `board`. `--demo` gets none.
- A failed write shows `pause failed: …` or `resume failed: …` in the footer
  until the next key. A write that went through reloads the board at once.
- `cargo nextest run -p b42-board -p b42 -p b42-acceptance --profile ci`: 538
  tests, 538 passed, after `cargo build --workspace`. The 9 tests of
  `pause_key` are among them.
- `cargo fmt --all --check` and clippy with `-D warnings` on the three crates
  ran without a finding.
- No test reaches `main.rs`; the running board was not tried by hand.

## Assumptions

- ASSUMPTION: the prompt belongs in the footer hint row, and its wording is
  free.
- ASSUMPTION: the note is trimmed, and a note of only spaces is no note.
- ASSUMPTION: what `p` asks is fixed when it is pressed. A refresh that changes
  the pause does not change the open line; `enter` then calls what it asked.
- ASSUMPTION: a resume when nothing is paused any more is not a failure and
  says nothing.
- ASSUMPTION: on the `--demo` board `enter` closes the line without a message.

## Owner answers

none

## Next

- The footer hint does not name `p`: the spec does not ask for it, and the hint
  has little room in a 40 column pane.
- `main.rs` has its own `login`, the same as the private one in
  `crates/b42/src/pause.rs`, which is outside this story's paths. A later
  change can share one.
