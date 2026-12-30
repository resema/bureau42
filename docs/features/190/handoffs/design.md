# Handoff: Design #190

## State

- The F190 parts are in `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md`.
- ADRs, all proposed:
  - `ADR-0054-a-limit-and-run-mode-per-agent-cli.md` replaces ADR-0053 and
    amends ADR-0009 (a CLI without interactive sessions runs headless).
  - `ADR-0055-the-story-cap-bounds-runs-going-on.md` amends ADR-0013 decision 3:
    the cap bounds story runs going on, and a story that only waits for a full
    limit does not count.
  - `ADR-0056-waiting-for-ci-counts-headless-stays.md` is new in this rerun. It
    amends ADR-0055 decision 2 and ADR-0054 decision 7.
- Both Check findings of this round are fixed in ADR-0056, arc42 06 and 08:
  - only a `building` story with `green_sha` empty, no run going on and a held
    Build is left out of the cap;
  - a step that another decision makes headless (`decide`, ADR-0036) stays
    headless on Claude too.
- A new ADR and no edit of ADR-0054 or ADR-0055, since Design never edits an
  existing ADR.
- Not changed: SYS-128, which the second finding asked to reword. Design may
  not change requirements.
- ADR-0036 is not on this branch and was not read. What is said of it comes from
  the quote in the Check finding.
- Sections 3, 4 and 7 have no file in this repository and were not created.
- No code, requirement, feature document or story plan changed. Nothing was
  built, run or tested.

## Assumptions

- ASSUMPTION: all names of new items (capability, module, columns, gate).
- ASSUMPTION: a run is inserted with its expected spend, which stays when it
  reports no tokens, also after a crash of the daemon.
- ASSUMPTION: a run `running` for 120 minutes or more counts as spend at its
  expected figure and no longer as in flight.
- ASSUMPTION: the cost of a run is fixed with the price read at its start.
- ASSUMPTION: a price entry needs `input`, `cached_input` and `output`.
- ASSUMPTION: a missing price is a wait, not a failed step.
- ASSUMPTION: the scheduler's gate gives the runner's own judgment, so it also
  counts what is expected of runs in flight. Today the scheduler looks only at
  the window's share.
- ASSUMPTION: the panes do not show reservations or missing prices; the daemon
  log does.
- ASSUMPTION: without interactive support a CLI runs headless instead of
  failing.
- ASSUMPTION: the owner accepts that more stories than `story_cap` can be in
  `building` while some wait to Build (ADR-0055, ADR-0056).
- ASSUMPTION: the migration takes the next free number (0044 in this branch).
- ASSUMPTION: #189 is merged first.
- ASSUMPTION: the other assumptions of `feature.md` hold as written there.
  Where it says that ADR-0009 is not amended here, ADR-0054 now does so.

## Owner answers

- Owner, 2026-12-27 (issue #190, as recorded in `feature.md`): a monthly and a
  daily Codex budget, both keys optional, a run needs room in both; $10 a month
  without the monthly key.
- Owner, 2026-12-27: the bug lane and the feature lane stay at one step at a
  time for both CLIs; `[agent]` is read from the settings file.
- Owner, 2026-12-24 (Q6 A of the Codex design): Codex runs headless.
- Owner, 2026-12-28 (as recorded in the Cut handoff): the scheduler gate must
  not wait for ever on an unread plan window; mark ADR-0053 superseded.
- Owner, 2026-12-28 (in the Check findings): a story waiting for CI still counts
  against the story cap; steps that another decision makes headless stay
  headless.

## Next

For the owner:

- Up for acceptance are ADR-0054, ADR-0055 and now ADR-0056. ADR-0056 is a
  third one, against your "only ADR-0054 and ADR-0055", because it carries your
  note of 2026-12-28 and the other two may not be edited.
- SYS-128 still reads "each Claude run as an interactive session", which does
  not fit `decide`. A wording that does: "each Claude run as an interactive
  session, unless another decision makes its step headless".
- ADR-0053 still reads `proposed`. ADR-0054 replaces it; story `story-gate`
  marks it superseded.
- Your concern of 2026-12-28, a gate that waits for ever on an unread window,
  does not arise: the daemon reads the usage on its own every 30 seconds.
- Accepting ADR-0055 lets more than 3 stories be in `building` while some wait
  to Build; no more than 3 story runs go on at once.
- Accepting ADR-0054 amends ADR-0009: Codex runs have no interactive pane, also
  with `B42_RUN_MODE=interactive`.
- The open points of the Shape handoff stand, SYS-45's cost line on the `runs`
  tab among them.
- Going back to a release from before F190 needs the new keys taken out of the
  settings file, or no run starts.

For Cut and Build:

- `stories.toml` already follows both points. Stories `runner-limit` and
  `story-gate` could cite ADR-0056 beside ADR-0054 and ADR-0055.
- `sys45_the_cost_line_has_today_the_window_and_the_runs_in_flight`
  (`crates/b42-board/tests/cost.rs`) changes with the Codex part of the cost
  line; story `cost-limits` names it.
- `b42-wire/src/agent.rs` maps refusals to `PlanWindowHeld`; the new refusals
  must join it. Its log lines say "plan window" and some drop the reason
  (`sched.rs`); the scenarios need the reason in the log.
- The claim of `next` with a feature cap (ADR-0030) is not in
  `b42-wire/src/features.rs` in this branch, though arc42 describes it. The
  code is the fact.
- Whichever of #190 and F188 is built second joins the bug put first with the
  gate. The "needs F188" scenario cannot run before F188 is merged.
