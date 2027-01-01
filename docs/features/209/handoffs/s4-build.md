# Handoff: Build 209/s4

## State

- `b42 adopt <issue> [--repo owner/name]` exists. The command is in
  `crates/b42/src/adopt.rs`.
- One new store function, `adoptions::replace_untaken_text`, gives a recorded
  feature or bug the adopted text unless its text was taken. It returns the
  kinds that keep an older text. It has no test of its own in `b42-store`; the
  command's tests cover it.
- One transaction holds the adoption, the replaced text, the close of the item
  (answered by `owner`) and the forgetting of the "told" mark.
- All 1887 tests run for `b42-store`, `b42` and the crates that depend on them
  pass (4 skipped), the 20 of `crates/b42/tests/adopt.rs` among them. Clippy
  with `-D warnings` passes for `b42` and `b42-store`. The doc tests were not
  run.
- No test file was changed.

## Assumptions

- ASSUMPTION: `--repo` must match the registered `owner/name` exactly, also in
  upper and lower case.
- ASSUMPTION: a refusal (unregistered or unclear repository, pull request,
  closed, incomplete history) exits with 2, a failed read or write with 1.
- ASSUMPTION: the command says that work keeps its older text only when the
  stored title or body differs from the adopted one.
- ASSUMPTION: the labels `bug` and `feature` count in any case of letters.
- ASSUMPTION: the notes of the command come before the printed text, so that
  the issue's text cannot pose as one of them.
- ASSUMPTION: a tab is a control character and is printed as `\u{9}`. A CR
  before a line feed is dropped from the output; the stored body keeps it.
- ASSUMPTION: "invisible format characters" are Unicode's `Cf`, the line and
  paragraph separators, the tag block with the variation selectors after it,
  and a few fillers that show as nothing. The variation selectors U+FE00 to
  U+FE0F are printed as they are, since emoji use them.

## Owner answers

none

## Next

- A feature in `exception` that would resume to `idea` keeps its older text:
  the spec replaces only a feature that is still `idea`. The intake of #260
  (`follow_edit`) does treat such a feature as `idea`.
- From s3: the query that reads an issue has not been run against real GitHub.
  `b42 adopt` depends on it too. Run it once before merging.
