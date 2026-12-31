# Handoff: feature-questions, Test step (feature #201)

## State

Tests only, in `crates/b42-feature/tests/question_feature.rs`. No stubs.

- 11 new tests, all failing because no feature lane records questions, asks
  the gate or passes answers on.
- `b42-feature`: 326 tests run, 315 pass, the 11 new ones fail. Clippy
  (`-p b42-feature --all-targets`) and `cargo fmt --all --check` pass.

What they cover:

- Demo "Shape asks nothing" and "no question".
- A Design question stops Cut; a Cut question stops Check, the T2 auto-pass,
  the `cut` item and the queue; a Rebase question stops the queueing.
- The gate before Shape, Design, Cut, Check, T1, T2 and queueing, also with
  a head that is already checked.
- The answer in the branch file, the stored copy, the Design, Cut, Check and
  Rebase packs, and the rebuilt description, also while still held.
- One toast per question, after the commit.
- One transaction: a database trigger refuses first the question insert, then
  the update of the feature's `state` or `rebased`.

## Assumptions

- ASSUMPTION: a tick of a held feature returns `Outcome::Waiting`, starts no
  run, raises no item and keeps the state.
- ASSUMPTION: "queueing" is gated only while there is no queue entry.
- ASSUMPTION: a toast goes through `FeatureInbox::toast`, once per item, in
  the order of the questions, after the state is committed.
- ASSUMPTION: a tick whose transaction fails returns `Err`.
- ASSUMPTION: both demo scenarios pass today on their negative half, so each
  test goes on to a marked question of a later step, which must raise an item.
- ASSUMPTION: a pack has the answer when one of its files holds both the
  question and the note; the file's name is free.
- ASSUMPTION: the gate in the `exception` state is not specified, so no test
  covers it.

## Owner answers

none

## Next

- `FeatureLane::gate` in `check.rs` is the Check step; the gate for questions
  is `b42_bug::question::gate` with `Work::Feature(id)`.
- Rebuild the description whenever `wrote` is true, also when `held` is true.
- `store::save` must still take `&PgPool` from `sched.rs` and `accept.rs`; no
  test calls it with a transaction.
- The tests read the stored copy after the gate and before a later step
  replaces it, so the gate's own write is what they see.
