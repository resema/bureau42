# Handoff: feature-questions, Build step (feature #201)

## State

Built, with one named test still failing because its assertion cannot hold.

- Accepted Design, Cut and Rebase handoffs: `save_step` (`brief.rs`) saves the
  feature, the stored handoff and the questions in one transaction, then
  toasts. A failed toast is only logged. The Shape handoff is not searched.
- The gate (`held` in `brief.rs`) is asked before Shape, Design, Cut, Check,
  raising T1, raising or passing T2 and queueing. It rebuilds the pull request
  description when it wrote answers.
- Design, Cut, Check and Rebase get `18-owner-answers.md` in their pack.
- `store::save` takes a pool or a transaction. `sched.rs` and `accept.rs`
  compile unchanged.

Checks: tests of `b42-feature`, `b42`, `b42-board`, `b42-acceptance`,
`b42-wire` and `b42d`: 844 run, 843 passed, 1 failed. `cargo clippy -p
b42-feature --all-targets -- -D warnings` and `cargo fmt --all --check` pass.

The failure is
`questions_are_saved_in_one_transaction_with_the_result_and_the_handoff`.
Line 683 of `question_feature.rs` expects `stored()` to be `(None, None)`.
`features.handoff` is `text not null default ''` (migration 0020), so a
feature with no handoff reads `(Some(""), None)`. I think the test is wrong:
no change inside the story paths can make that column read as `None`.

Second attempt, after the CI failure: the same run gave the same result (844
run, 843 passed, 1 failed at line 683), and clippy and fmt pass. The CI output
I got holds only the database log, so that CI failed on this test is an
inference. In a scratch clone outside the repository, with only line 683
changed to `(Some(String::new()), None)`, all 11 tests of the file passed. The
test file here is unchanged, and so is the code. CI will stay red until the
assertion or the schema changes.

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

none

## Next

- QUESTION: CI fails on line 683 of `question_feature.rs`. May the assertion be
  changed to `(Some(String::new()), None)`? I recommend it. The other way is a
  migration that makes `features.handoff` nullable, outside this story.
- A later Design or Cut run writes its handoff file anew, so earlier answer
  blocks in that file are gone. The answers still reach the pack.
- `wrote` is not stored: a tick that stops between the gate and the rebuild
  does not rebuild the description again.
