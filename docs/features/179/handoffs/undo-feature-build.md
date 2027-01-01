# Feature 179 undo-feature build handoff

## State

- The feature lane carries out an open undo of `intent`, `cut`,
  `protected-path` and `retry`, before it looks at the feature's state
  (`carry_undo` and `rewind` in `crates/b42-feature/src/shape.rs`).
- It cancels the feature's queue entries, closes its open items and the pull
  requests of unmerged stories, and reverts what was merged. Then it puts the
  branch back and asks again. No step runs.
- `run_lane` also selects every feature with an open undo, in any state.
- The 13 story tests pass. Nextest with the CI profile passed for
  `b42-feature` and `b42-wire` (583 tests) and for their dependents `b42`,
  `b42-board`, `b42-acceptance` and `b42d` (637 tests). Clippy passed for the
  two changed crates, and the format check passed.
- **The undo is not live yet.** Nothing outside tests implements `UndoHost` or
  calls `with_undo`. Until then the lane only holds a feature with an open
  undo.
- **A real `retry` records no head yet.** The owner asked for it (inbox item
  638), but `crates/b42-auto/src/decide.rs` is outside this story's paths. The
  lane already uses the head once it is recorded.

## Assumptions

- ASSUMPTION An undone `retry` reverts only what the queue merged after the
  decision. The other cases revert every merged pull request of the feature:
  the design pull request, the stories, then the Accept step.
- ASSUMPTION When the plan is reverted, the rows in `stories` are deleted once
  the revert is published, so the scheduler starts none of them. The next plan
  loads them again. `story_numbers` keeps their numbers. The rows stay deleted
  if the revert then fails in the queue.
- ASSUMPTION The `accepts` row is set to `dropped` at the stop and deleted
  after a revert, so Accept can run again.
- ASSUMPTION An unmerged story's pull request is closed; its branch is kept.
- ASSUMPTION A dropped feature stays dropped: what was merged is reverted,
  nothing is asked.
- ASSUMPTION A raised item shows the last stored Check result; Check does not
  run again.
- ASSUMPTION The state that an undone `retry` returns to follows from the step
  named in the recorded item ("What was tried: ... ran").
- ASSUMPTION Without a recorded head, a reverted design pull request is not
  rebuilt. The raised item says so, and the feature keeps the old pull request
  number.
- ASSUMPTION A failed revert ends the undo as `undo-core` records it. The lane
  then goes on from the unchanged state.

## Owner answers

Inbox item 638:

```text
Owner (relayed by Claude): go back. When bureau42 decides `retry`, record the
branch head at decision time in auto_decisions.head (fingerprint stays null;
no migration; add a code-doc note that for a retry `head` is the head before
the rerun, since migration 0045's comment says 'null where no diff was
judged'). On undo with nothing merged, reset the branch to that head (story
undo-feature spec: 'Where nothing was merged the branch goes back to the
judged head'; SYS-98 'stop the work it let through that is not merged').
Where a decision has no recorded head (decided before this change), keep the
branch as it is and say so in the raised item. The bug lane (story undo-bug)
does the same.
```

Inbox item 646:

```text
Question:
Which story records the branch head in `decide.rs` when bureau42 decides `retry`, and adds the code-doc note? Until it does, an undone `retry` leaves the branch as it is.

Answer:
Claude on the owner's behalf: No open story of F179 does. decide.rs belongs to the shipped stories pass and undo-core. Filed as bug #418 (the bug lane builds it): on a retry the pass records the branch head in auto_decisions.head, with the code-doc note. This story keeps as it is: use the head when one is recorded; with none, keep the branch and say so in the undo's Inbox text (owner, item 638). Don't touch decide.rs.
```

Inbox item 647:

```text
Question:
Which story builds the live `UndoHost` (revert, branch restore and reapply over git) and passes it to `with_undo` in `crates/b42d/src/main.rs`?

Answer:
Claude on the owner's behalf: Story demo (F179.17). Its spec says 'wire whatever is still loose between them', and its paths hold crates/b42d/src/main.rs, crates/b42-wire/src/features.rs, daemon.rs and lib.rs. It builds the live UndoHost in b42-wire from the revert port of undo-core (crates/b42-wire/src/revert.rs) and passes it to with_undo in main.rs. This story stays with the trait, the fakes and the tests; note in the handoff that the undo is not live until demo.
```

Inbox item 648:

```text
Question:
May bureau42 answer an item that an undo raised again? Nothing in the decision pass stops it from giving the undone answer a second time.

Answer:
Claude on the owner's behalf: No. SYS-98 (docs/requirements/system.md, 'SYS-98 Undo') says the system shall 'put the question to the owner again', so an item raised again after an undo goes to the owner and bureau42 leaves it. No ADR or StR changes. The check belongs in the pass (classify.rs and decide.rs, shipped stories), so it is filed as bug #419. This story only raises the item again; it adds no check of its own outside its paths.
```

## Next

- QUESTION: Which story records the branch head in `decide.rs` when bureau42
  decides `retry`, and adds the code-doc note? Until it does, an undone
  `retry` leaves the branch as it is.
- QUESTION: Which story builds the live `UndoHost` (revert, branch restore and
  reapply over git) and passes it to `with_undo` in `crates/b42d/src/main.rs`?
- QUESTION: May bureau42 answer an item that an undo raised again? Nothing in
  the decision pass stops it from giving the undone answer a second time.
- `undo-story`: `sched.rs` does not look for an open feature undo. A story
  that is running when the undo starts is not stopped, as no record names its
  container. Between the request and the lane's first tick the scheduler may
  still start one.
- No test covers an undo of a `built` or `accepted` feature, a failed revert,
  or a `retry` with a recorded head.
