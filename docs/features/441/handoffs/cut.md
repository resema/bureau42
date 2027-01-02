# #441 cut: up to 2 bug steps at once per repository

## State

- Wrote `docs/features/441/stories.toml` with four stories, built one after
  the other: `cap-data`, `first-slots`, `run-slot`, `lane-tasks`.
- No two run side by side: once `run-slot` refuses a second run of a bug, an
  existing test in `first_bug.rs` would fail unless `first-slots` has changed
  it before.
- SYS-220 to SYS-226 are each built by a story; SYS-112 (amended) too.
- `lane-tasks` is the last story and holds the acceptance tests (`f441.rs`).
- Rerun: the four stories keep their ids and numbers. As the owner's note
  asks, `run-slot` gained two changed tests and their files, each named
  `parallel_plan_runs_share_only_the_host_read_and_reserve_the_last_slot_once`,
  in `plan_login.rs` and `plan_login_kimi.rs` of `crates/b42-wire/tests/`.
  Each starts three runs of one bug at once; they change to three bugs and
  show the same about the plan window. The rest of the cut is unchanged.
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
- ADR-0083 is approved as written; this rerun is only for the open check
  finding on the two plan login tests (owner's note, relayed by Claude).

## Next

- For Test and Build: this test in `crates/b42-wire/tests/daemon.rs` asserts
  one step at a time with no `bug_cap`, so it changes in `lane-tasks`:
  `bug143_a_new_issue_is_recorded_while_a_step_of_the_repo_runs`.
- If each story is merged to `main` on its own: from `first-slots` until
  `lane-tasks`, a bug put first holds feature runs while another bug's step
  runs, although the lane still runs one step at a time. That is the delay
  #442 removed, back for that time.
- `docs/features/188/feature.md` still states the one-slot rule; no story
  edits it.
