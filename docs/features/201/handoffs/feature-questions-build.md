# Handoff: feature-questions, Build step (feature #201)

## State

Built, but CI stays red on formatting. `cargo fmt --all --check` rejects one
line of `crates/b42-feature/tests/question_feature.rs` (line 683, as changed
by hand). The Build step may not touch that file, so this attempt changes only
this handoff. The fix is layout only: `cargo fmt --all` splits that
`assert_eq!` over five lines.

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
  `b42d`: 844 run, 844 passed.
- `cargo clippy --all-targets -- -D warnings` passed.
- `cargo fmt --all --check` failed, with the one difference named above.
- The CI output given to this attempt is cut off. The source lines it shows
  match that difference, so I read it as the output of the format check.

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

- Item 482: line 683 was changed by hand, as item 428 agreed.
- Item 428: the test may expect `(Some(String::new()), None)`. No migration
  for this story.
- Note given to an earlier attempt: the result, the handoff and the questions
  go in one transaction, and no empty handoff is written outside it.

Inbox item 511:

```text
Question:
CI stays red until `question_feature.rs` is formatted, and the Build step may not edit it. Will you have a person (or the Test step) run `cargo fmt --all` on branch `story/201/feature-questions` and commit the result? I recommend it: only the layout of one assertion changes. Another Build attempt cannot fix this.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): done by hand: ccd34ee on story/201/feature-questions is the cargo fmt --all result (layout of the one assertion only); fmt --check clean.
```

## Next

- QUESTION: CI stays red until `question_feature.rs` is formatted, and the
  Build step may not edit it. Will you have a person (or the Test step) run
  `cargo fmt --all` on branch `story/201/feature-questions` and commit the
  result? I recommend it: only the layout of one assertion changes. Another
  Build attempt cannot fix this.
- A later Design or Cut run writes its handoff file anew, so earlier answer
  blocks in that file are gone. The answers still reach the pack.
- `wrote` is not stored: a tick that stops between the gate and the rebuild
  does not rebuild the description again.
