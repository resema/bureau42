# ADR-0034: An undo reverts by pull request and rewinds through the lane

- Status: proposed, all of it `ASSUMPTION`.
- Requirements: SYS-97, SYS-98
- Design: [feature 179](../../features/179/feature.md)

## Context

The owner may undo a decision hours after it, when the work it let through may
be running, queued or merged. No state in bureau42 goes backwards today, only
a lane writes its bug's or feature's row, and protected paths bind every merge
(ADR-0021). A lane holds its lock through long agent runs, so another writer
cannot count on getting it.

## Decision

1. **An undo is a request.** `b42 auto undo <n>` records it. The lane that
   owns the thing carries it out in place of its next tick. A thing with an
   open undo starts no step and no merge, and auto mode answers nothing about
   it.
2. **Stop first.** Its queue entry is cancelled, its open items are closed, and
   its running container is removed.
3. **History is never rewritten on the default branch.** What was merged
   because of the decision is reverted by one pull request from an `undo/<n>`
   branch, through the merge queue, under SYS-62. The `undo` is no approval.
4. **What "because of it" means** comes from records, not from git:

   | Decision | Reverted |
   | --- | --- |
   | `intent`, `cut` | every merged pull request of the feature |
   | protected path of a story | that story and the shipped ones after it |
   | protected path of a bug or design | that pull request |
   | `retry`, `send back` | what the reruns it started merged |
   | open question | the decision pull request, if it was merged |

5. **The question is asked by the same code as before.** After the revert the
   thing goes back to the state that asks, with the undone change on a fresh
   branch (the default branch, then the change applied again), so its lane
   raises the item as usual. Where nothing was merged, the branch goes back to
   the head that was judged. An open question is opened again in its document.
6. **Where it cannot, it says so.** A conflict, a red revert, `send back` or
   `drop` on the revert, or a migration that has run ends the undo in an Inbox
   exception. Nothing is forced, and the owner finishes by hand.
7. **A deploy and a `deny` have no undo.** A deploy that holds the change is
   not rolled back; the next one carries the revert.

## Options considered

| Option | Means |
| --- | --- |
| **A. Revert PR, lane rewind (proposed)** | History and protection hold |
| B. Reset the default branch | Loses history, goes around the queue |
| C. Only file an issue to revert | The owner does what SYS-98 asks |
| D. Hold merges until reviewed | Work stops, against StR-21 |

With A each lane needs a way back.

## Consequences

- Each lane gets rewind paths that run only on an undo, and each needs tests.
- A revert takes back code, not what that code did to stored data.
- Later work that leans on the reverted change but is not recorded as after it
  shows only as a conflict or red CI.
- CI has to run on `undo/` and `keep/` branches, and the queue has to require
  its checks there as it does for the lanes (SYS-63).
