# Handoff: Cut #201

## State

- `docs/features/201/stories.toml` holds ten stories, `F201.1` to `F201.10`.
- Order: `question-items`, then `answer-gate`. After the gate the bug, feature,
  story and accept lanes and the cleanup can be built side by side.
- `marker-playbooks` depends on nothing. `board-waits` needs only
  `question-items`. `question-demo` comes last.
- SYS-140 to SYS-146 are each built by at least one story.
- One existing test changes: the table list test in `b42-store`.
- After Check's finding, `bug-questions` and `feature-questions` also hold
  their crate's `store.rs`, so their saves can join the questions' transaction.
- Nothing was run or tested. No code, requirement or design file changed.

## Assumptions

- ASSUMPTION: SYS-146 needs no code, as #179 is not built; `question-items`
  carries it by adding no automatic answerer.
- ASSUMPTION: the note rule applies to the option `answer` of a `question`
  item only, so existing items of that kind with other options still answer.
- ASSUMPTION: the toast of a question goes through a new method of the Inbox
  ports, as the lanes insert the item themselves.
- ASSUMPTION: telling that an issue is closed needs a new forge call; I found
  none in the code.
- ASSUMPTION: the withdrawal pass lives in a new `b42-wire` module and is
  timed in `b42d/src/main.rs`, which arc42 05 does not list.
- ASSUMPTION: `question-items` may need a manifest change in `b42-bug`, so
  `Cargo.toml` and `Cargo.lock` are in its paths.
- ASSUMPTION: the save functions of both `store.rs` files can take a pool or a
  transaction, so callers in other stories need no edit.

## Owner answers

none

## Next

- The lane stories cannot edit `question.rs`, so `answer-gate` has to give an
  API that serves all four lanes.
- Protected paths are touched by `question-items`, `answer-gate`,
  `marker-playbooks`, `bug-questions`, `feature-questions`, `story-questions`,
  `accept-questions` and `question-cleanup`; their merges ask the owner.
