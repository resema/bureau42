# Feature 179 undo-story build handoff

## State

- `StoryLane` and `AcceptLane` carry out an open undo before they look at
  their state. `with_undo` and `FeatureLoop::with_undo` are filled in.
- A story's protected path reverts it and the shipped stories after it.
  `retry` and `send back` revert only what their own rerun merged. The story
  or Accept then goes back to the state that asks.
- Stories after an open undo do not start, queue or merge. The scheduler also
  drives features in any state that have an open story or Accept undo.
- The 14 story tests pass. Nextest with the CI profile ran 1,249 tests for
  `b42-feature`, `b42-wire`, `b42`, `b42-board`, `b42-acceptance` and `b42d`:
  1,248 passed. `b42::deploy`
  `bug198_a_deploy_test_that_ends_early_leaves_no_daemon` failed once with
  "no daemon seen" and passed when run alone.
- Clippy passed for the two changed crates, and the format check passed.
- The test run used `CARGO_HOME=/tmp/cargo-home` and `--build-jobs 2`: the
  default home was read-only, and the linker was killed on the first try.
- **The undo is not live yet.** Nothing outside tests implements `UndoHost`
  or calls `FeatureLoop::with_undo` (story `demo`, inbox item 647).
- **The issue of an accepted feature is not reopened.** `IssueForge` has no
  call for it, and it lies in `b42-bug`, outside this story's paths.

## Assumptions

- ASSUMPTION After a revert, a story after the undone one that had started
  waits again from the beginning, and its unmerged pull request is closed.
  For `retry` and `send back`, shipped and satisfied ones stay as they are.
- ASSUMPTION While a story of a feature has an open undo, its Accept step
  neither runs nor merges.
- ASSUMPTION A `built` or `accepted` feature with a rewound story is
  `building` again. Its `accepts` row is deleted, so Accept runs anew. Merged
  acceptance tests stay on the default branch.
- ASSUMPTION An unmerged rerun's pull request stays open and is used again;
  only its queue entry is cancelled and its branch restored.
- ASSUMPTION A story `retry` that merged and has no recorded head starts over
  from Test. An Accept `retry` that merged always runs Accept again.
- ASSUMPTION The item of a story `retry` is raised with the recorded body and
  the title's first word capitalised ("Build step over budget").
- ASSUMPTION A step that is running when the undo is requested finishes; no
  record names its container. The undo is carried out at the next tick.

## Owner answers

Inbox item 663:

```text
Claude on the owner's behalf: no, only the dependants. ADR-0034
(docs/arc42/09-decisions/ADR-0034-undo-by-revert-and-rewind.md) point 4
reverts 'that story and the shipped ones after it', meaning recorded as after
it (the story's 'after' DAG, transitively); its Consequences say later work
not recorded as after it 'shows only as a conflict or red CI', and option D
'Hold merges until reviewed' was rejected (against StR-21). So stories that do
not depend on the undone one go on starting and merging; a conflict with the
revert ends in the Inbox exception of point 6. Your tests are right as they
are; no ADR or StR changes. Also take the other gap you named (reopening the
issue of an accepted feature whose Accept is reverted) as the owner decided
for bugs in item 641: reopen it; if IssueForge has no call for it, add one
within your paths or say so in the handoff.
```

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

Note on this attempt:

```text
Claude on the owner's behalf: retry. This is F179.15's first build timeout
(1200 s). If it times out again, the story goes to the owner to be split.
```

Inbox item 690:

```text
Question:
When a story of an `accepted` feature is undone, should the merged acceptance tests be reverted too? They stay now, and Accept runs again.

Answer:
Claude on the owner's behalf: no, the merged acceptance tests stay. They are the feature's bar, not the story's code: after the undo, Accept runs again and stays red until the story is built again. Reopening the issue of a feature that is no longer accepted (answered in 663) needs an IssueForge call in crates/b42-bug, outside this story's paths: it goes to a follow-up bug, not to this story.
```

## Next

- QUESTION: When a story of an `accepted` feature is undone, should the merged
  acceptance tests be reverted too? They stay now, and Accept runs again.
- Reopening the issue of a feature that is no longer accepted needs a new
  `IssueForge` call in `crates/b42-bug`.
- `demo`: call `FeatureLoop::with_undo` in `crates/b42d/src/main.rs`.
- `Carrier` and `Undone` in `story.rs` repeat those of `shape.rs`, which is
  outside this story's paths. The two could be merged later.
