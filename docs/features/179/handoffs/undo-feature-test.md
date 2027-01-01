# Feature 179 undo-feature test handoff

## State

- Added 11 tests in `crates/b42-feature/tests/undo.rs`: `intent`, `cut`,
  protected-path approval, `send back` and `retry`, each not merged and
  merged, and a protected-path send back not merged.
- Added 2 tests in `crates/b42-wire/tests/undo_feature.rs`: `run_lane`
  carries an undo of a `planned` and of a `building` feature.
- Stubs, added lines only:
  - `crates/b42-feature/src/ports.rs`: trait `UndoHost`.
  - `crates/b42-feature/src/shape.rs`: `FeatureLane::with_undo`, body
    `todo!()`.
- All 13 tests fail on that `todo!()`. With `with_undo` returning `self` for
  one trial run, all 13 compiled, ran their setup and failed on an assertion
  about the missing undo. The stub is back to `todo!()`.
- Only these two test binaries were run. `CARGO_HOME` of the run was
  read-only, so a temporary one under `/tmp` was used.

## Assumptions

- ASSUMPTION The lane gets the undo's live side through `with_undo`, as
  `Ports` literals in existing tests must keep compiling. `UndoHost` reverts,
  removes a container, restores a branch and applies a change again.
- ASSUMPTION "The judged head" is `auto_decisions.head`. Not merged:
  `restore_branch(feature/<n>, head)`. Merged: `reapply_branch` with the same
  head, then a new pull request, for `intent`, `cut`, protected path and
  `send back`.
- ASSUMPTION A `retry` records no head, so the tests pin no branch call and
  no pull request for it.
- ASSUMPTION The state that asks is `shaped` for `intent` and for a `send
  back` of it, `cut` for `cut`, `cut-ok` with a new queue entry for a
  protected path, and `exception` (same resume state) for `retry`.
- ASSUMPTION A pull request counts as merged by its queue entry or by
  `pr_merge_sha`. The test host names a merge commit only for a merged entry.
- ASSUMPTION The revert list is the design pull request and then the shipped
  stories, oldest first.
- ASSUMPTION The item raised again after a `send back` shows the judged
  draft, not the rerun's text kept in `features.detail`.
- ASSUMPTION The exception raised again after an undone `retry` names the
  failed step in its title, and no step runs again.

## Owner answers

Inbox item 638:

```text
Question:
A `retry` has no judged head. Where nothing was merged, should the branch stay as it is, or go back to the head from before the rerun (which would have to be recorded)?

Answer:
Owner (relayed by Claude): go back. When bureau42 decides `retry`, record the branch head at decision time in auto_decisions.head (fingerprint stays null; no migration; add a code-doc note that for a retry `head` is the head before the rerun, since migration 0045's comment says 'null where no diff was judged'). On undo with nothing merged, reset the branch to that head (story undo-feature spec: 'Where nothing was merged the branch goes back to the judged head'; SYS-98 'stop the work it let through that is not merged'). Where a decision has no recorded head (decided before this change), keep the branch as it is and say so in the raised item. The bug lane (story undo-bug) does the same.
```

## Next

- `state::allowed` forbids the rewinds (such as `planned` to `shaped`, or
  `exception` to `exception`). Give the undo its own path; existing unit
  tests in `state.rs` still hold for normal ticks.
- `FeatureLane::tick` must look for `b42_auto::undo::open` for
  `Thing::Feature` before the state match, also in `planned` and `building`.
  `run_lane` must select such features too.
- Call `carry` with the feature's queue entry and open item, and rewind only
  when the request is `done`. It needs `Reverter` and `Containers` adapters
  over `UndoHost`.
- The live `UndoHost` is not covered by tests. It has to be built (revert over
  `LiveReverter`, branch restore and reapply over git) and passed to
  `with_undo` where the daemon makes the lane. `crates/b42d/src/main.rs` is
  outside this story's paths.
- The tests leave open what happens to the rows in `stories` after an undo.
  Loading a plan again keeps existing rows (`on conflict do nothing`), so
  reverted stories must not stay `shipped`.
- QUESTION: A `retry` has no judged head. Where nothing was merged, should the
  branch stay as it is, or go back to the head from before the rerun (which
  would have to be recorded)?
