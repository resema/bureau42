# Handoff: Design #179

## State

- Added auto mode to arc42 sections 5, 6 and 8.
- ADRs: ADR-0035 replaces ADR-0033 as a whole, with the same point numbers.
  ADR-0034 (undo by revert pull request, rewind in the lane) stands. ADR-0033
  is unchanged on the branch. All are `proposed`.
- The main shape: a new crate `b42-auto`, a pass in `b42d` beside the lanes,
  answers written to the same Inbox row with an author, new tables and one
  migration.
- Rerun after Check. The deciding run was not restricted: a headless run skips
  all permissions. ADR-0035 point 6 now gives it its own command line and
  checks, and says what token and network it keeps.
- arc42 08 now says what changes in the pack and in each playbook so that
  bureau42's note never reads as the owner's.
- `stories.toml` is unchanged: Design may not edit it. It does not yet cover
  the two points above (see Next).
- No code, requirement or `feature.md` changed. Nothing was run, tested or
  measured.

## Assumptions

- ASSUMPTION: all names, the pass every 10 seconds, 3 deciding runs at a time,
  a 90 second run timeout and a 400 000 character limit on the diff.
- ASSUMPTION: the deciding run is headless, works in a clone of the default
  branch and gets the changes as context files.
- ASSUMPTION: Claude Code 2.1.358 takes the flags and path rules of ADR-0035
  point 6, and its first output line names the tools and the mode. If not, the
  runs give no proposal or the restriction is weaker than written.
- ASSUMPTION: "no write access" of `feature.md` allows the one proposal file in
  the run's throwaway clone.
- ASSUMPTION: the deciding run always uses Claude, whatever `[agent]` says.
- ASSUMPTION: bureau42's note is told apart by a marker in its text, so the
  owner's file name `30-owner-note.md` and existing tests stay.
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

For Cut (`stories.toml` must change):

- `decide-run` (F179.9) builds and tests ADR-0035 point 6. Add to its paths
  `crates/b42-agent/src/lib.rs`, `crates/b42-agent-claude/src/**` and
  `crates/b42-agent-claude/tests/**`, and replace "headless, no allow list" in
  its spec with point 6 and its tests (arc42 08 "Tests of auto mode").
- One story, `author-lanes` (F179.6) for instance, takes the pack and the
  playbooks of arc42 08 "Who answered". Add to its paths
  `crates/b42-pack/src/lib.rs` and `playbooks/` `accept.md`, `build.md`,
  `cut.md`, `design.md`, `fix.md`, `rebase.md`, `reproduce.md`, `resolve.md`,
  `shape.md`, `test.md`. No existing test has to change.
- Specs that cite ADR-0033 should cite ADR-0035; the point numbers match.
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

For the owner:

- The restriction of the deciding run is not proven. Run the real-CLI test of
  arc42 08 before using auto mode for the first time.
- Auto mode may approve a change to its own rules, to the merge queue and to
  the agent adapter: the files that wait (SYS-94) name none of them.
  Recommended: add `crates/b42-auto/**`, `crates/b42-queue/**` and
  `crates/b42-agent-claude/**`. The design did not, because SYS-94 is the
  approved list.
- "Within 2 minutes" (SYS-92) is not proven. A run starts a container and reads
  a repository, and a backlog at switch-on or the usage guard can take longer.
- A merged undo is by far the largest part. If it is too much, a first version
  could revert and end in an Inbox item without asking again, which would need
  SYS-98 changed.
