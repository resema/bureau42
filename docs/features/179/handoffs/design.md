# Handoff: Design #179

## State

- Added auto mode to arc42 sections 5, 6 and 8.
- New: ADR-0033 (bureau42 answers within fixed rules in code; an agent only
  proposes) and ADR-0034 (undo by revert pull request, rewind in the lane).
  Both are `proposed`.
- The main shape: a new crate `b42-auto`, a pass in `b42d` beside the lanes,
  answers written to the same Inbox row with an author, new tables and one
  migration.
- No code, requirement or `feature.md` changed. Nothing was run, tested or
  measured.

## Assumptions

- ASSUMPTION: all names, the pass every 10 seconds, 3 deciding runs at a time,
  a 90 second run timeout and a 400 000 character limit on the diff.
- ASSUMPTION: the deciding run is headless, works in a clone of the default
  branch and gets the changes as context files.
- ASSUMPTION: a `permission` item gets a run too, as `feature.md` says one run
  per item, although the only answer is `deny`.
- ASSUMPTION: bureau42's approval of a protected path holds only for the whole
  diff it judged, which is stricter than the owner's (ADR-0021 point 3).
- ASSUMPTION: after a T1 that bureau42 approved, a later change to the
  stakeholder requirements stops T2 from passing on its own.
- ASSUMPTION: nothing is decided while a deploy holds.
- ASSUMPTION: the whole of ADR-0034, above all which merges count as made
  "because of" a decision and how the question is asked again.
- ASSUMPTION: the next migration number is free for this feature.

## Owner answers

The answers of 2026-12-27 as `feature.md` records them: a time is always set;
ADR and stakeholder requirement changes wait; a deploy may be approved unless
the risk of losing data is high; such a risk waits; bug fixes are decided
within these rules.

## Next

For the owner:

- Auto mode may approve a change to its own rules and to the merge queue: the
  files that wait (SYS-94) name neither. Recommended: add `crates/b42-auto/**`
  and `crates/b42-queue/**` to them. The design did not, because SYS-94 is the
  approved list.
- "Within 2 minutes" (SYS-92) is not proven. A run starts a container and reads
  a repository, and a backlog at switch-on or the usage guard can take longer.
- A merged undo is by far the largest part. If it is too much, a first version
  could revert and end in an Inbox item without asking again, which would need
  SYS-98 changed.

For Cut:

- Add `crates/b42-auto/**` to `ask` in `bureau42.toml`, and `undo/` and `keep/`
  to CI's push branches and the queue's required checks. All are protected
  paths.
- This feature's own migration changes the step check of `step_runs`, so by its
  own rule its deploy is high risk and waits.
- `step_runs` rows without bug or feature are new: check every reader of the
  table (cost, board, reports, stuck look, usage guard).
- Today no step can be stopped from outside; undo needs that (remove the
  container, as the lost-run code does).
- The feature, story and Accept lanes each need their own rewind.
