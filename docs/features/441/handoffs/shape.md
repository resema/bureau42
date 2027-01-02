# #441 shape: up to 2 bug steps at once per repository

## State

- Written: `docs/features/441/feature.md`, StR-151 and SYS-220 to SYS-226.
  No code, test, ADR or arc42 change.
- Rerun after the Check step: SYS-220 now excepts the holds (pause, deploy and
  the others), and the demo of a bug put first pauses bureau42, so that the free
  slot is still empty when the owner chooses.
- Rerun after the owner's note of 2027-01-02: corrected the assumption on what a
  bug put first holds while it waits for a bug slot. Only `feature.md` and this
  handoff changed; no requirement did.
- Rerun after a second Check finding: SYS-226, one assumption and two demo
  scenarios now say what a bug put first holds while another bug runs and a slot
  is still free (feature runs too).
- This branch does not have that change yet: ADR-0043 here is not amended, and
  SYS-112 here still says "of any bug or feature". PR #451 and #442 were not
  read.
- Today `lane_locked` in `crates/b42-wire/src/daemon.rs` runs the agent steps in
  one sweep, one at a time. The polls beside it stop before an agent step.
- `Claims` in the same file already lets only one task tick a bug.
- `bug_cap` does not exist. `story_cap` is read in
  `crates/b42-bug/src/policy.rs`.

## Assumptions

- ASSUMPTION: every item under "Assumptions" in `feature.md`.
- ASSUMPTION: the Check step (bureau42, not the owner) quotes ADR-0043 on the
  default branch: "its repository has a run `running`, it holds the runs of
  other bugs only, not those of features". It also names an exception in SYS-112
  there. Neither text is on this branch, so neither was compared.
- ASSUMPTION: StR-151's reason (a long step should not keep the next bug
  waiting) is taken from the issue's description, not from owner words. The
  owner has since accepted StR-151; its text is left as it was.

## Owner answers

- "Feature, cap of 2" (2027-01-01 ~22:45 CET, relayed by Claude, issue #441).
  Rank given with it: in `next` right after F435.
- 2027-01-02, relayed by Claude, ask mode: "StR-151 ok. Fix one assumption: a
  bug put first that waits for a bug slot holds only other bugs' runs, not
  feature runs (stories, Shape, Accept), as decided in #442 and written in
  ADR-0043 as amended by PR #451."

## Next

For the design and build steps:

- A bug put first that waits for a bug slot holds other bugs' runs only, not
  feature runs (owner; #442; PR #451). Today `tick_first` runs only at the start
  of a sweep, and `poll` skips bugs with a step due. A freed or free slot must
  tick the chosen bug first, or the hold blocks other bugs' runs until the sweep
  ends (SYS-224).
- Build on PR #451's ADR-0043. Check there that SYS-112's words, "of any bug or
  feature", are covered for a bug that waits for a slot.
- ADR-0043's condition must change with this feature: feature runs go on only
  once all `bug_cap` slots of the repository are taken, not as soon as one of
  its runs is `running` (SYS-226). The code that decides the hold needs the cap
  too, and today's rule in `main` must change with it. Check SYS-112's
  exception against SYS-226.
- `behind` in `crates/b42-store/src/first.rs` reports `Wait::OtherBug` for any
  running step of another bug. It needs the cap, which comes from
  `bureau42.toml`; the store does not read that today (SYS-225).
- Each step must still reserve its run through `run_step` (SYS-38).
- The pool has 10 connections (`crates/b42-store/src/lib.rs`). Twice as many
  bug runs make more short reads of it; `crates/b42-wire/tests/bug423.rs` covers
  one run per repository only (SYS-223).
- Docs that will be out of date once built: the row "one step per bug or
  feature lane" in `docs/arc42/08-crosscutting-concepts.md`, the wait "the
  running step of another bug" in `docs/arc42/05-building-blocks.md`, the module
  comment of `daemon.rs`, and the first "Bad" consequence of ADR-0043 (compare
  with PR #451's text first).

For the owner: a second slot spends the plan window faster. SYS-38 still bounds
it, but feature and story runs can get less of it.
