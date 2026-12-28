# Handoff: Design #190

## State

- The F190 parts are in `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md`.
- ADRs, both proposed:
  - `ADR-0054-a-limit-and-run-mode-per-agent-cli.md` replaces ADR-0053 and
    amends ADR-0009 (a CLI without interactive sessions runs headless).
  - `ADR-0055-the-story-cap-bounds-runs-going-on.md` is new in this rerun. It
    amends ADR-0013 decision 3: the cap bounds story runs going on, and a
    story that only waits for a full limit does not count.
- The Check finding on ADR-0013 is fixed by ADR-0055 and not by editing
  ADR-0054, since Design never edits an existing ADR.
- The Check finding on story `story-gate` is correct: `usage_loop` in
  `crates/b42d/src/main.rs` calls `plan_usage::refresh` every 30 seconds. arc42
  05 and 06 now say that the gate reads no usage and that this loop keeps the
  reading current. `stories.toml` is Cut's and is not changed.
- ADR-0009, ADR-0013, ADR-0053 and ADR-0054 are unchanged, so their own text
  does not point to the ADRs that amend or replace them.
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
  `building` while some wait for a limit (ADR-0055).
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

## Next

For Cut, in `stories.toml`, story `story-gate`:

- Drop the gate's own usage read: the paragraph on it, its test under "Done
  when" (expired reading, no run going on), and the arc42 sentence that the
  gate reads a due usage first. The usage loop already keeps the reading
  current. arc42 05 and 06 need no edit by a story, and
  `crates/b42-agent/src/fake.rs` was likely in its paths for that test only.
- Cite ADR-0055 beside ADR-0054 for the story cap.

For Cut, as before:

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

For the owner:

- Your concern of 2026-12-28, a gate that waits for ever on an unread window,
  does not arise: the daemon reads the usage on its own every 30 seconds. So
  the gate needs no read of its own. If a read fails, no Claude run starts and
  the log says why, as today.
- Accepting ADR-0055 lets more than 3 stories be in `building` while some wait
  for a limit; no more than 3 story runs go on at once.
- Accepting ADR-0054 amends ADR-0009: Codex runs have no interactive pane, also
  with `B42_RUN_MODE=interactive`.
- ADR-0053 still reads `proposed`. ADR-0054 replaces it, so accept only
  ADR-0054. Changing its status line is a step Design may not take.
- The open points of the Shape handoff stand, SYS-45's cost line on the `runs`
  tab among them.
- Going back to a release from before F190 needs the new keys taken out of the
  settings file, or no run starts.
