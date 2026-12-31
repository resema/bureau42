# Handoff: Build 179/cli

## State

- New `crates/b42/src/auto.rs` holds `b42 auto on --for <time>`, `off`,
  `review [--all]`, `keep <n>` and `undo <n>`. `lib.rs` exports it and
  `main.rs` calls it.
- `cargo nextest run --profile ci -p b42`: 276 passed, 0 failed, 0 skipped.
  The 13 `f179_` tests of `auto_cli.rs` are among them.
- No crate depends on `b42` (`cargo tree --invert b42`).
- `cargo clippy -p b42 --all-targets -- -D warnings` is clean.
- No test file changed.
- `on` refuses a missing or unreadable time before it connects. Refusals of
  `on`, `keep` and `undo` exit with 2 and say why on stderr.

## Assumptions

- ASSUMPTION: a time is a whole number above 0 with `s`, `m`, `h` or `d`.
  Combined forms such as `1h30m` are refused.
- ASSUMPTION: `off`, `review` and `review --all` all remember that the list was
  opened (`review::list_opened`), since each prints it. The spec does not say
  this.
- ASSUMPTION: an error of `keep` or `undo` that does not come from the database
  is a refusal (exit 2).
- ASSUMPTION: `off` when auto mode is not on is no error. It prints "auto mode
  is off" and the critical list.
- ASSUMPTION: the lists also show each decision's state (open, keep only, kept,
  undone) and its author in the words of `author_words`.

## Owner answers

none

## Next

- `keep` and `undo` only record the review. Removing the mark from a document
  and carrying out an undo belong to other stories.
- `on` confirms with the time as typed, not with the clock time of the end.
