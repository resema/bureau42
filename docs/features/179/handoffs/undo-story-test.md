# Feature 179 undo-story test handoff

## State

- Added 12 tests in `crates/b42-feature/tests/undo_story.rs`:
  - protected path of a story and `send back`, each not merged and merged;
  - story `retry` not merged (with and without a recorded head) and merged;
  - Accept `retry` not merged and merged;
  - a story after an open undo does not start, is not queued when `green`,
    and does not stay in the queue.
- Added 2 tests in `crates/b42-wire/tests/undo_story.rs`: the feature loop
  carries out a story undo of a `built` feature and an Accept undo of an
  `accepted` one.
- Stubs, added lines only, each body `todo!()`:
  - `crates/b42-feature/src/story.rs`: `StoryLane::with_undo`.
  - `crates/b42-feature/src/accept.rs`: `AcceptLane::with_undo`.
  - `crates/b42-wire/src/features.rs`: `FeatureLoop::with_undo`.
- All 14 tests fail on these stubs. In a trial run with the stubs returning
  `self`, all 14 failed on the missing undo. The scheduler test was changed
  after that run and tried again alone, with the same result.
- `cargo nextest run` with the CI profile over `b42-feature`, `b42-wire`,
  `b42`, `b42-board`, `b42-acceptance` and `b42d`: 1,235 passed, and only the
  14 new tests failed.
- `CARGO_HOME` was read-only, so `/tmp/cargo-home` was used.

## Assumptions

- ASSUMPTION The state that asks is: `queued` with a new entry that has no
  asked item (protected path, `send back`), and `exception` with the same
  resume state and a new item (`retry`).
- ASSUMPTION A `send back` is undone like the protected-path approval: not
  merged, the branch goes back to the judged head; merged, it is reverted and
  reapplied on a new pull request.
- ASSUMPTION "The shipped ones after it" are stories merged later. The tested
  one also depends on the undone story, and one shipped before stays.
- ASSUMPTION A reverted later story is no longer `shipped` or `satisfied`. Its
  further state is not pinned.
- ASSUMPTION A `send back` reverts only its own story's rerun. A story that
  merged later on its own stays shipped.
- ASSUMPTION "No story after an open undo" covers the stories that depend on
  the undone one. Independent stories are not pinned.
- ASSUMPTION Accept has only `retry` decisions, as auto mode leaves the
  protected paths of an Accept pull request to the owner.
- ASSUMPTION A `built` feature with a rewound story is `building` again, and
  an `accepted` one with a rewound Accept is `built` again.
- ASSUMPTION A `retry` merged pins no branch call.
- ASSUMPTION Without a recorded head the raised item's body mentions both
  "head" and "branch".
- ASSUMPTION The daemon hands the undo host to the story and Accept lanes with
  `FeatureLoop::with_undo`, as `FeatureLane` keeps its own private in
  `shape.rs`, which is outside this story's paths.

## Owner answers

Inbox item 638, as recorded in the `undo-feature` handoffs:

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

Inbox item 663:

```text
Question:
While a story has an open undo, should stories that do not depend on it also stop starting and merging? The tests only require it for the dependants.

Answer:
Claude on the owner's behalf: no, only the dependants. ADR-0034 (docs/arc42/09-decisions/ADR-0034-undo-by-revert-and-rewind.md) point 4 reverts 'that story and the shipped ones after it', meaning recorded as after it (the story's 'after' DAG, transitively); its Consequences say later work not recorded as after it 'shows only as a conflict or red CI', and option D 'Hold merges until reviewed' was rejected (against StR-21). So stories that do not depend on the undone one go on starting and merging; a conflict with the revert ends in the Inbox exception of point 6. Your tests are right as they are; no ADR or StR changes. Also take the other gap you named (reopening the issue of an accepted feature whose Accept is reverted) as the owner decided for bugs in item 641: reopen it; if IssueForge has no call for it, add one within your paths or say so in the handoff.
```

## Next

- `StoryLane::tick` and `AcceptLane::tick` have to look for an open undo
  (`Thing::Story`, `Thing::Acceptance`) before their state match. Accept must
  do so before it returns for a feature that is not `built`.
- `sched.rs` selects only `planned` and `building` features for stories, and
  `built` or unclosed `accepted` ones for Accept. Open undos need to be added.
- `sched.rs` or `StoryLane` has to hold the dependants of an undone story. The
  queue's `blocked` check covers only the entry's own story, so a queued
  dependant has to leave the queue.
- `FeatureLoop::new` builds the lanes. `with_undo` has to rebuild them and
  keep a gate set by `with_gate`.
- The story `demo` has to call `FeatureLoop::with_undo` too, not only
  `FeatureLane::with_undo`.
- No test covers reopening the issue of an `accepted` feature whose Accept is
  reverted; `IssueForge` has no call for it.
- QUESTION: While a story has an open undo, should stories that do not depend
  on it also stop starting and merging? The tests only require it for the
  dependants.
