# Handoff: board-waits, Build step (feature #201)

## State

Built, in `crates/b42-board/src/db.rs` only. An open question now counts as
waiting for the owner:

- `load_steps`: `needs_you` of a feature or bug is true with its own open item
  or an open question. A feature's story and acceptance questions count, as
  their rows in `questions` name the feature.
- `load_db`: a feature with an open question is not in "stuck over 1 h".

Checks: `cargo fmt --all --check` passes. `cargo nextest run -p b42-board
--profile ci`: 202 passed. `cargo clippy -p b42-board --all-targets -- -D
warnings` passes. The full workspace run was not made; CI has to give it.

## Assumptions

- ASSUMPTION: a question is open while its item has no `answer`; `settled_at`
  does not matter.
- ASSUMPTION: "stuck over 1 h" stays a figure of features only.
- ASSUMPTION: `load_prs` needs no change, as it does not tell waiting by an
  open item.

## Owner answers

none

## Next

- The module table in `crates/b42-board/src/dbpane.rs` and its `why` text
  still speak of "an open inbox item" only. That file is outside this story's
  paths.
