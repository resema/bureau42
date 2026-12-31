# Handoff: Test 179/cli

## State

- `crates/b42/tests/auto_cli.rs` has 13 `f179_` tests. They run the built
  `b42` on a `TestSchema` with inserted records.
- No stubs and no production code.
- `cargo nextest run --profile ci -p b42`: 263 passed, 13 failed. The failures
  are the 13 new tests, because `b42` has no `auto` command yet.
- `cargo tree --invert b42` names no dependent crate.
- `cargo fmt --all` and clippy on the new test are clean.

## Assumptions

- ASSUMPTION: a refusal exits with a code other than 0 and says why on stderr.
  The tests do not pin 1 or 2.
- ASSUMPTION: the refusals of `keep` and `undo` hold the texts of
  `b42_auto::review` (`no decision <n>`, `already kept`, `already undone`,
  and `keep` for a deploy).
- ASSUMPTION: a refusal of `on` names `--for` or says "time". `0m` and a word
  such as `soon` are refused like a missing time.
- ASSUMPTION: `review`, `review --all` and `off` print to stdout, and each
  decision shows its number, question, answer, why and undo text unshortened.
- ASSUMPTION: the critical list does not print the text of a decision that is
  not critical, or that was kept or undone.
- ASSUMPTION: `review --all` names the author of each decision with the words
  of `b42_inbox`'s `author_words`: before `keep` the text holds "unconfirmed"
  and not "the owner", afterwards "the owner" and not "unconfirmed". No header
  or footer may hold the other words.
- ASSUMPTION: `b42 auto review` calls `review::list_opened`, so that the board
  stops saying that decisions wait. The story's spec does not say this.

## Owner answers

none

## Next

- `Refused` and `refuse` in `crates/b42/src/lib.rs` are the way to refuse.
- Use `b42_auto::switch::{on, off}` and `b42_auto::review`; `b42` already
  depends on `b42-auto` and `b42-inbox`.
- `review::Decision` does not say whether a record is critical or who answered
  beyond `review`. Every record is bureau42's, so `review` is enough to word
  the author.
- The tests set the first decision number to 4711.
