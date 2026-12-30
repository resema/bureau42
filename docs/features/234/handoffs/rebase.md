# Handoff: Rebase #234

## State

- Merged `origin/main` into `feature/234` with a merge commit. No commit was
  rewritten.
- Five files had conflicts: arc42 05, 06 and 08, `stakeholder.md` and
  `system.md`. Each keeps both sides, the default branch's text first and the
  text of #234 after it, so #234 is still "at the end" in arc42.
- In arc42 05 both sides shared a closing code fence and a table header. Each
  section now has its own. No prose was changed.
- StR-101, StR-102, SYS-170 to SYS-176 and ADR-0073 are unchanged. No
  requirement ID or ADR number occurs twice.
- The merge brings in code from the default branch. Nothing was built or
  tested, and no code was changed by hand.

## Assumptions

- ASSUMPTION: the order of the intro sentences in arc42 does not matter beyond
  keeping the default branch's first.
- ASSUMPTION: `first.rs` (#188) and the deciding pass of auto mode (#179) are
  still not built. I looked for them by file name only; the table `auto_left`
  exists in a migration.

## Owner answers

none

## Next

- For Build: the default branch changed code that the stories touch, among it
  `sched.rs`, `engine.rs`, `deploy.rs`, `main.rs` and `stuck.rs`. The stories
  were cut before this merge and were not checked against that code.
- For Build of `record`: the highest migration is now 0047. Take the next free
  number at the time.
- For the lanes of #190 and #199: their documents, merged here, do not name the
  pause. This concerns the gate and the table of holds of #190, and
  `b42 install` of #199 (SYS-137), which SYS-174 does not cover.
- The notes in `cut.md` for the owner and for Accept still apply.
