# Handoff: feature-questions, Build step (feature #201)

## State

Built. The formatting failure is fixed: the test file was formatted by hand
(item 511), and the owner's note says CI is green on that commit. This attempt
changes no code, only this handoff.

- Accepted Design, Cut and Rebase handoffs: `save_step` (`brief.rs`) saves the
  feature, the stored handoff and the questions in one transaction, then
  toasts. A failed toast is only logged. The Shape handoff is not searched.
- The gate (`held` in `brief.rs`) is asked before Shape, Design, Cut, Check,
  raising T1, raising or passing T2 and queueing. It rebuilds the pull request
  description when it wrote answers.
- Design, Cut, Check and Rebase get `18-owner-answers.md` in their pack.
- `store::save` takes a pool or a transaction. `sched.rs` and `accept.rs`
  compile unchanged.

Why the stored handoff of a refused save reads `Some("")`: migration
`0020_handoff.sql` declares `features.handoff` as
`text not null default ''`, so it is not a partial write. `handoff_step`,
written by the same statement, reads `None`.

Checks in this attempt:

- Tests of `b42-feature`, `b42`, `b42-board`, `b42-acceptance`, `b42-wire` and
  `b42d`: 844 run, 844 passed, the 11 of `question_feature` among them.
- `cargo clippy --all-targets -- -D warnings` passed.
- `cargo fmt --all --check` passed.

## Assumptions

- ASSUMPTION: the gate is not asked before Rebase (arc42 06) or before reading
  the answer to a T1 or T2 item that is already raised.
- ASSUMPTION: Shape gets no answers in its pack, as no step that can ask runs
  before it.
- ASSUMPTION: the run line of a description rebuilt after the gate is the one
  of the step in `handoff_step`.
- ASSUMPTION: the answers count against the pack limit of Design, Cut and
  Check; they are never left out. Rebase has no limit.

## Owner answers

All given by Claude on the owner's behalf.

- Note to this attempt: the red CI was the format check on `7a2312e`;
  `ccd34ee` formats the file and its CI is green. No code change needed.
- Item 511: `cargo fmt --all` was run by hand (`ccd34ee`), layout of one
  assertion only.
- Item 482: line 683 was changed by hand, as item 428 agreed.
- Item 428: the test may expect `(Some(String::new()), None)`. No migration
  for this story.
- Note given to an earlier attempt: the result, the handoff and the questions
  go in one transaction, and no empty handoff is written outside it.

## Next

- A later Design or Cut run writes its handoff file anew, so earlier answer
  blocks in that file are gone. The answers still reach the pack.
- `wrote` is not stored: a tick that stops between the gate and the rebuild
  does not rebuild the description again.
