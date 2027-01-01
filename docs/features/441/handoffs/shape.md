# #441 shape: up to 2 bug steps at once per repository

## State

- Written: `docs/features/441/feature.md`, StR-151 and SYS-220 to SYS-225.
  No code, test, ADR or arc42 change.
- Rerun after the Check step: SYS-220 now excepts the holds (pause, deploy and
  the others), and the demo of a bug put first pauses bureau42, so that the free
  slot is still empty when the owner chooses.
- Today `lane_locked` in `crates/b42-wire/src/daemon.rs` runs the agent steps in
  one sweep, one at a time. The polls beside it stop before an agent step.
- `Claims` in the same file already lets only one task tick a bug.
- `bug_cap` does not exist. `story_cap` is read in
  `crates/b42-bug/src/policy.rs`.

## Assumptions

- ASSUMPTION: every item under "Assumptions" in `feature.md`.
- ASSUMPTION: StR-151's reason (a long step should not keep the next bug
  waiting) is taken from the issue's description, not from owner words.

## Owner answers

- "Feature, cap of 2" (2027-01-01 ~22:45 CET, relayed by Claude, issue #441).
  Rank given with it: in `next` right after F435.

## Next

For the design and build steps:

- A bug put first holds every other run (ADR-0043), other bug steps too. Today
  `tick_first` runs only at the start of a sweep, and `poll` skips bugs with a
  step due. A freed or free slot must tick the chosen bug first, or the hold
  blocks all runs until the sweep ends (SYS-224).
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
  comment of `daemon.rs`, and the first "Bad" consequence of ADR-0043.

For the owner: a second slot spends the plan window faster. SYS-38 still bounds
it, but feature and story runs can get less of it.
