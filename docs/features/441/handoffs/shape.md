# #441 shape: up to 2 bug steps at once per repository

## State

- Written: `docs/features/441/feature.md`, StR-151 and SYS-220 to SYS-226.
  This feature's own commits change no code, test, ADR or arc42 text.
- Latest rerun (Check finding, 2027-01-02): corrected the claim that
  `bug_cap = 1` behaves as today. SYS-221 and `feature.md` now count merge and
  test-change runs against `bug_cap`, in any state of the bug.
- Earlier rerun (owner's note on the check, 2027-01-02): `main` is merged into
  the branch. SYS-112's exception now applies only when all `bug_cap` slots of
  the repository are taken. The intro of the feature's section in `system.md`
  no longer says that SYS-112 holds as before. This edits an existing entry, on
  the owner's instruction. SYS-226 and `feature.md` are unchanged.
- Rerun after the Check step: SYS-220 now excepts the holds (pause, deploy and
  the others), and the demo of a bug put first pauses bureau42, so that the free
  slot is still empty when the owner chooses.
- Rerun after the owner's note of 2027-01-02: corrected the assumption on what a
  bug put first holds while it waits for a bug slot. Only `feature.md` and this
  handoff changed; no requirement did.
- Rerun after a second Check finding: SYS-226, one assumption and two demo
  scenarios now say what a bug put first holds while another bug runs and a slot
  is still free (feature runs too).
- The branch now has #442's change (PR #451): ADR-0043 and the code let
  features start as soon as another bug of the repository has a run `running`.
  That is today's rule for one slot. It differs from SYS-112 and SYS-226 as
  written here until this feature is built.
- Today `lane_locked` in `crates/b42-wire/src/daemon.rs` runs a sweep, which
  runs agent steps one at a time, and polls beside it. The polls stop only
  before `recorded` and `red` bugs (`step_next`). So they can start a merge run
  (`queued`, no queue entry) or an approved test change (`green`) beside the
  sweep's step (`merge_main`, `open_pr` in `crates/b42-bug/src/lane.rs`).
- `Claims` in the same file already lets only one task tick a bug.
- `bug_cap` does not exist. `story_cap` is read in
  `crates/b42-bug/src/policy.rs`.

## Assumptions

- ASSUMPTION: every item under "Assumptions" in `feature.md`.
- ASSUMPTION: merge and test-change runs take a bug slot (bureau42's Check step;
  not confirmed by the owner).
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
- 2027-01-02, "Claude on the owner's behalf": "intent ok, one fix as your check
  proposes. Bring the branch up to date with main first. Amend SYS-112's
  exception so it applies only when all bug_cap slots of the repository are
  taken (then feature runs start and no other bug's run starts), and drop the
  line that SYS-112 holds unchanged. SYS-226 and the ADR-0043 amendment stay as
  written; they match the owner's answer on #715 (#442, ADR-0043 as amended by
  #451). StR-151 ok (owner)."

## Next

For the design and build steps:

- The cap must be checked where a run starts, not by the bug's state:
  `step_next` misses merge runs and test changes from `green` (SYS-221).

- A bug put first that waits for a bug slot holds other bugs' runs only, not
  feature runs (owner; #442; PR #451). Today `tick_first` runs only at the start
  of a sweep, and `poll` skips bugs with a step due. A freed or free slot must
  tick the chosen bug first, or the hold blocks other bugs' runs until the sweep
  ends (SYS-224).
- ADR-0043's condition must change with this feature: feature runs go on only
  once all `bug_cap` slots of the repository are taken, not as soon as one of
  its runs is `running` (SYS-112, SYS-226). The code that decides the hold
  (`holds` in `crates/b42-store/src/first.rs`) needs the cap too.
- These still state or test the one-slot rule of #442 and must follow:
  ADR-0043 (decision 2, the second "Bad" consequence), "The owner puts a bug
  first" in `docs/arc42/06-runtime-view.md`, the assumption and the scenario
  "another bug's step runs" in `docs/features/188/feature.md`, and the #442
  tests in `crates/b42-store/tests/first.rs` and
  `crates/b42-runner/tests/first_bug.rs`.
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
  comment of `daemon.rs`.

For the owner: a second slot spends the plan window faster. SYS-38 still bounds
it, but feature and story runs can get less of it.
