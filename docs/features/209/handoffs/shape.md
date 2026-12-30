# Handoff: Shape #209

## State

- Wrote `docs/features/209/feature.md` (vision, assumptions, five demo
  scenarios).
- Added StR-81, StR-82 and SYS-150 to SYS-157.
- Fixed the three Check findings in a second commit: how `b42 adopt` picks the
  repository, SYS-157 as the exception to SYS-1 and SYS-16, and the part of
  ADR-0001 that no longer holds.
- Reused SYS-1, SYS-16, SYS-30 and SYS-82.
- No code, test or ADR changed. No tests were run.
- The code and the issue disagree. The issue says that since #207 bureau42
  leaves alone issues by others, and cites `github.rs` on `bug/183`. The
  checkout used here has no author check and no `edited_by_others`:
  `open_issues` in `crates/b42-wire/src/github.rs` takes every open issue with
  the label. The `bug/183` code was not available to this step.

## Assumptions

- ASSUMPTION: #207 is merged before this feature is built.
- ASSUMPTION: the title is adopted and watched like the body.
- ASSUMPTION: any change by someone other than the owner, the author included,
  ends the adoption.
- ASSUMPTION: the command prints the recorded text and asks no confirmation.
- ASSUMPTION: "owner only" means the command on the owner's host.
- ASSUMPTION: the owner's own issue edited by others can be adopted too.
- ASSUMPTION: adopting adds no label and releases no feature.
- ASSUMPTION: there is no command to take an adoption back.

The full list is in `feature.md`.

## Owner answers

none

## Next

For the owner, at T1:

- The author can change the issue after you read it and before you run the
  command; the changed text is then adopted. The command prints what it took,
  but work may start before you have read it (a bug does). If that is not
  enough, ask for a confirmation before anything is recorded.
- GitHub's page does not show HTML comments in an issue. Read the text the
  command prints.

For Design and Cut:

- Check first whether #207 is on the default branch. If it is not, this feature
  has nothing to lift and SYS-156 has no item to extend.
- Read what #207 does for work already recorded when its issue is edited, and
  whether later steps read the issue again or a stored copy (SYS-153).
- Design must record in an ADR that ADR-0001's "Anyone who can open an issue on
  the repository can start the lane" no longer holds since #207. No ADR in this
  checkout says so.
- SYS-157 also covers what #207 is said to do. If #207 brought its own
  requirement for that, keep one of the two and deprecate the other.
- A body may carry the marker `<!-- b42:acceptance ... -->`, which the bug lane
  counts as red proof (SYS-54). Adopting such an issue accepts the marker.
