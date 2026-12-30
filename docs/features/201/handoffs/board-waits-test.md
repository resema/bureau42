# Handoff: board-waits, Test step (feature #201)

## State

Added `crates/b42-board/tests/question.rs` with five tests. No stubs and no
production code. All five fail on their assertions, because
`crates/b42-board/src/db.rs` looks only at a bug's or feature's own
`inbox_item_id`. `cargo fmt --all --check` and clippy on the new test pass.
The full workspace run was not made; only the new test file was run.

Covered:

- `load_steps`, one test each: a bug question, a feature question, a story
  question and an acceptance question. Each lights its bug or feature, and no
  longer does once answered.
- `load_db`, "features stuck over 1 h": a feature with an open question
  (feature, story or acceptance) is not counted, and is again once answered.

## Assumptions

- ASSUMPTION: "waits for the owner" in `db.rs` is the `needs_you` flag of
  `load_steps` and the "stuck over 1 h" query of `load_db`. `load_prs` tells it
  by state, not by an open item, so no test changes what it shows.
- ASSUMPTION: a question is open while its item has no `answer`. Whether
  `settled_at` is set does not matter: an answered question no longer waits
  for the owner, also before the answer is written.
- ASSUMPTION: the "stuck over 1 h" figure stays a figure of features only; a
  bug is not added to it.

## Owner answers

none

## Next

- In `db.rs`, three queries need the extra condition: features and bugs in
  `load_steps`, and `stuck` in `load_db`. Join `questions` to `inbox_items`
  on `questions.inbox_item_id` with `answer is null`; match `bug_id` or
  `feature_id`. A story or acceptance row has its `feature_id` set.
- The tests insert `questions` rows directly, with no inbox item on the bug,
  feature, story or accept row.
- The module table in `crates/b42-board/src/dbpane.rs` and its `why` text
  speak of "an open inbox item". That file is outside this story's paths.
