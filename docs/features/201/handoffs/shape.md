# Handoff: Shape #201

## State

- Wrote `docs/features/201/feature.md` with assumptions and seven demo
  scenarios.
- Added StR-71, StR-72 and SYS-140 to SYS-144.
- Reused SYS-9, SYS-10, SYS-11, SYS-12, SYS-20, SYS-30 and SYS-32. No existing
  entry was changed.
- No code, test or ADR changed. Nothing was run or tested.
- The issue and the code differ on one point. The issue says the answer reached
  Fix by a hand edit of `bugs.handoff`. In the code I read
  (`crates/b42-bug/src/lane.rs`, `prompts.rs`), the Fix prompt and context pack
  take `bugs.body`, the failing tests and the CI output, not `bugs.handoff`. I
  found no path from that column to the step. The Reproduce handoff file is in
  the branch Fix clones. I did not check the run of #196 itself.

## Assumptions

- ASSUMPTION: a question is a `QUESTION:` list item in `## Next`; unmarked text
  raises nothing.
- ASSUMPTION: the hold covers later agent steps, T1, T2 and the merge; a
  story's question holds that story only.
- ASSUMPTION: the item is of a new kind `question` with one option `answer`,
  whose note is the answer.
- ASSUMPTION: the daemon commits the answer into the asking handoff on the
  branch and also puts it into the next step's prompt.
- ASSUMPTION: a question is an owner touch like an exception.
- The rest is in `feature.md` under `## Assumptions`.

## Owner answers

none

## Next

For the owner, at T1:

- A question is found only if the step marks it. A step that asks in plain
  prose, as on #196, is still missed if it ignores the instruction. Catching
  that would need a reader of free text, which this draft does not have.
- Holding the merge means a question in a Fix or Build handoff delays a pull
  request whose CI may already be green.
- SYS-26 allows two Inbox items from `idea` to `planned`, and SYS-43 and SYS-56
  name exceptions as the only touch. A question adds one. The draft leaves
  those entries as they are.

For Design and Cut:

- The daemon's commit moves the branch head. Check what that does to the stored
  `red_sha` and `green_sha`, to the queue's CI wait and to protected-path
  approval (SYS-62).
- Story and Accept handoffs are kept in other places than bug and feature ones
  (`stories.handoff`, `accepts.handoff`).
- A crash between accepting a handoff and raising its items must neither lose
  a question nor raise it twice (SYS-14).
- The playbooks in `playbooks/` carry the handoff text that SYS-140 extends.
- A new Inbox kind likely needs a migration.
