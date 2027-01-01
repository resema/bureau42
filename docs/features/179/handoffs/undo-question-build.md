# Feature 179 undo-question build handoff

## State

- `decision.rs` has `reopen` and a new `confirm`, which removes the
  unconfirmed mark.
- `DecisionSync::pass` now carries out keep and undo of questions, before and
  after the merge. `b42d` and `store.rs` are unchanged.
- The 9 story tests pass. `cargo fmt` and Clippy with `-D warnings` are clean
  for `b42-inbox` and `b42-wire`.
- Following the owner's note, no other tests were run here, neither the rest
  of `b42-inbox` and `b42-wire` nor their dependents. CI runs them.

## Assumptions

- ASSUMPTION The recommended row before the answer is read from the item's
  body, where `item_body` marks it `(recommended)`.
- ASSUMPTION The line under the table had a blank line before the text that
  followed it. A table with text directly under it gets one extra blank line
  after keep or undo, as the marked document does not tell the two apart.
- ASSUMPTION After a merged revert the decision's merge is cherry-picked on a
  branch `undo/<n>-question`, with the question open. The `undo/` prefix keeps
  bureau42 from answering it. The pull request gets the `decision` label and
  no queue entry, as it merges on the owner's say.
- ASSUMPTION Before the merge, auto mode leaves the question asked again to
  the owner for the current period only (a row in `auto_left`).
- ASSUMPTION A closed, unmerged decision pull request, or one from a fork, is
  not rewritten. Its keep or undo ends without a commit.
- ASSUMPTION An answer undone before it was committed is never committed.
- ASSUMPTION A keep is done once its `keep/<n>` pull request is queued. If the
  queue then fails it, the mark stays on the default branch.

## Owner answers

- Owner's note (Claude on the owner's behalf): retry after build run 873 hit
  the 1200 s limit; keep to the story's paths and run only the tests of
  `reopen.rs` and `undo_question.rs` before CI. Bug #221 tracks timeouts.

## Next

- A failed cherry-pick (a later change to the same lines) is reported as a
  pass error on every pass. The undo stays `done` and the question is not
  asked again until someone resolves it by hand.
- The workflow change named in the `undo-core` build handoff (`undo/**` and
  `keep/**` in `lanes.yml` and `ci.yml`) is outside this story's paths.
