# Handoff: resolve of story board-line (feature #188)

## State

- The merge queue ended with `checks failed: markdown`. The MD038 finding in
  `board-line-build.md` is fixed in commit 5ecb3c6, made before this step.
- Merged `origin/main` into `story/188/board-line` again. No conflicts, and
  nothing was changed by hand except this handoff.
- `markdownlint-cli2` 0.25.0 reports 0 issues in 278 files. It ran on Node 20
  and warned that it wants Node 22 or later.
- After `cargo build --workspace`, the tests of `b42-board`, `b42` and
  `b42-acceptance` pass (432 of 432). `cargo fmt --all --check` is clean.
- From the earlier resolve (first merge of main): in
  `crates/b42-board/src/db.rs` the `use crate::plan` line imports both this
  story's `plan` and main's `Waiting`. Main's wait `Wait::WeekWindow` (#233)
  shows on the board line with the words of `first.rs`.

## Assumptions

- ASSUMPTION: the CI version of markdownlint-cli2 judges these files as version
  0.25.0 did here.
- ASSUMPTION: the words of `first.rs` are right for the seven day wait on the
  board, as for the other waits that are a clause of their own.
- ASSUMPTION: a 40 column pane may cut the seven day wait before its end time.
  The spec only asks that the text is cut to the pane.

## Owner answers

- Note answered for the owner (delegated 2026-12-30): MD038 in
  `board-line-build.md:14` was fixed by hand; retry the merge.

## Next

- No test in `first_line.rs` renders the seven day wait; tests were not
  changed in this step.
- Run `cargo build --workspace` before testing `b42-acceptance` by package;
  without `b42d` several of its tests fail or time out.
