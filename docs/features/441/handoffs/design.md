# #441 design: up to 2 bug steps at once per repository

## State

- Added ADR-0083 (a bug slot is taken where a run is recorded). It replaces one
  sentence of ADR-0043's decision 2 and the matching consequence; ADR-0043's
  file is not edited.
- Changed arc42 05 (a "Bug slots" block; wait 7 of a chosen bug), 06 (the bug
  put first; new "Bug steps run side by side") and 08 (holds; new "Bug steps
  side by side"; one table row).
- After the Check step's findings, arc42 06 was corrected: a round takes the
  chosen bug before intake, as the older scenario and arc42 05 say, and the
  F190 paragraph no longer says the bug lane runs one step at a time.
- Sections 3, 4, 7 and 9's other ADRs are unchanged. No code, requirement or
  feature document changed. Nothing was run; this is from reading the code.
- The owner's note approves the intent: the ADR-0043 change follows the #442
  decision and goes to the owner as a protected change in Design's pull request.
  Here that change is ADR-0083.

## Assumptions

- ASSUMPTION: every item under "Assumptions" in `feature.md`.
- ASSUMPTION: counting merge and test-change runs under `bug_cap` stays
  unconfirmed (the note given to this run says so).
- ASSUMPTION: a run started by hand takes no slot and is not refused by the cap.
- ASSUMPTION: a second run of a bug that has a run `running` is refused by hand
  too (SYS-222).
- ASSUMPTION: the cap is copied to `repos.bug_cap`, so it can lag behind
  `bureau42.toml` until the lane next has a step due.
- ASSUMPTION: the names `repos.bug_cap`, `step_runs.bug_slot` and `slots.rs`.
- ASSUMPTION: a failed intake is logged and the round goes on. Today it ends
  the sweep after the chosen bug; only the poll logs it and goes on.
- ASSUMPTION: the note's words reach this step as "Claude on the owner's
  behalf"; it is taken as the correction, not as owner words.

## Owner answers

- "Feature, cap of 2" (2027-01-01 ~22:45 CET, relayed by Claude, issue #441).
- A bug put first that waits for a bug slot holds only other bugs' runs, not
  feature runs (2027-01-02, relayed by Claude, #442).
- StR-151 ok (owner, relayed in the note on this run).

## Next

For Cut and Build:

- `holds` in `crates/b42-store/src/first.rs` must count slots against
  `repos.bug_cap` instead of any running run; `holds_bugs` stays. `behind` names
  `Wait::OtherBug` only with all slots taken.
- `lane_locked` in `crates/b42-wire/src/daemon.rs` changes from sweep plus poll
  to rounds with a `JoinSet`. Use spawned tasks, not futures joined in one task:
  `workspace::prepare` blocks its thread. Update the module comment.
- The #442 tests in `crates/b42-store/tests/first.rs` and
  `crates/b42-runner/tests/first_bug.rs` assume one slot: set `bug_cap` to 1 or
  take two slots. Tests that record a second run of a bug with a `running` row
  would now be refused.
- `crates/b42-wire/tests/bug423.rs` covers one run per repository; add two
  (SYS-223).
- `docs/features/188/feature.md` still states the one-slot rule in an assumption
  and in the scenario "another bug's step runs". This step did not edit it.
- A second slot spends the plan window faster; feature and story runs can get
  less of it.
