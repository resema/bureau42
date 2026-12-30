# Handoff: Resolve 179/author

## State

- Merged `origin/main` into `story/179/author`. One conflict, in
  `crates/b42-inbox/src/store.rs`: the `use sqlx` lines.
- Main's late answer to a replaced `deploy` offer (#300) now sits in
  `answer_as`, which has a connection and no pool. `answer_superseded` takes
  that connection and opens its transaction on it.
- Only `answer` carries a late answer over. `answer_as_bureau42` on a replaced
  offer returns `AlreadyAnswered` and changes nothing, so bureau42 cannot
  approve a deploy through the newer offer.
- `cargo nextest run --profile ci` for `b42-inbox` and every crate that depends
  on it: 1259 passed, 1 skipped. `cargo fmt --check` is clean, and so is
  clippy on `b42-inbox`, `b42-queue` and `b42-wire`.

## Assumptions

- ASSUMPTION: the late answer of #300 is the owner's alone; for bureau42 the
  first answer stands (SYS-10).
- ASSUMPTION: the spec's words for bureau42 hold for every item whose row says
  `bureau42`, also one that b42d closed outside auto mode.

## Owner answers

none

## Next

- No test covers `answer_as_bureau42` on a replaced offer.
- A replaced offer now lists as `answered by bureau42 in auto mode,
  unconfirmed (ASSUMPTION)`, without a decision number, though auto mode did
  not close it. An item closed as `adopted` by bureau42 reads the same way.
- A question that main's withdrawal pass closes as `cleared` leaves
  `answered_by` at its default, so it lists as `answered by the owner`. That
  code is in `crates/b42-wire/src/question.rs`, outside this story.
- QUESTION: should items that b42d closes by itself (replaced offer, adopted
  issue, cleared question) name no author, or plain `bureau42`, instead of
  the texts above? It is left as the two stories build it.
