# #441 cut: up to 2 bug steps at once per repository

## State

- `docs/features/441/stories.toml` has three stories, built one after the
  other: `cap-data` (F441.1), `run-slot` (F441.3), `lane-tasks` (F441.4).
- Rerun for the check finding on the story order: `first-slots` (F441.2) is
  folded into `lane-tasks`, so `first::holds` and `waits_for` change in the
  story that makes the lane run steps side by side. Number 2 is not used again.
- `run-slot` now changes the `first_bug.rs` test that records a second run of
  a bug with a `running` row. Its changed form holds before and after
  `lane-tasks`.
- SYS-220 to SYS-226 are each built by a story; SYS-112 (amended) too.
- `lane-tasks` is the last story and holds the acceptance tests (`f441.rs`).
- No code, requirement, arc42, ADR or feature text changed. Nothing was run;
  the list of existing tests that change is from reading the code.

## Assumptions

- ASSUMPTION: every item under "Assumptions" in `feature.md` that ADR-0083
  does not settle.
- ASSUMPTION: in `lane-tasks`, no other step task starts while the chosen
  bug's task is going and the choice still names it. ADR-0083 only says the
  chosen bug comes first; tasks started together would ask in any order.
- ASSUMPTION: the slot and same-bug refusals are judged after the plan window
  or budget, so the existing refusal tests keep their errors.
- ASSUMPTION: the new migration takes the next number free at build time.

## Owner answers

- "Feature, cap of 2" (2027-01-01 ~22:45 CET, relayed by Claude, issue #441).
- A bug put first that waits for a bug slot holds only other bugs' runs, not
  feature runs (2027-01-02, relayed by Claude, #442).
- ADR-0083 is approved as written (owner's note on an earlier rerun, relayed
  by Claude).

## Next

- For Test and Build: `run-slot` and `lane-tasks` both change tests in
  `crates/b42-runner/tests/first_bug.rs`, each a different one.
- `docs/features/188/feature.md` still states the one-slot rule; no story
  edits it.
