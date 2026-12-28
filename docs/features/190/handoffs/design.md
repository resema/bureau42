# Handoff: Design #190

## State

- Added the F190 parts to `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md`.
- New ADR: `ADR-0053-a-limit-per-agent-cli.md` (proposed).
- The design: a capability of the adapter picks the limit; `step_runs` gets
  `agent`, `cost_usd` and `cost_estimated`; a new `b42-store` budget module
  judges Codex runs; the scheduler asks a per-step gate; the runner runs a CLI
  without interactive sessions headless.
- Sections 3, 4 and 7 have no file in this repository and were not created.
- No code, requirement or feature document changed. Nothing was built, run or
  tested.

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
- ASSUMPTION: the migration takes the next free number (0044 in this branch).
- ASSUMPTION: #189 is merged first.
- ASSUMPTION: the other assumptions of `feature.md` hold as written there.

## Owner answers

- Owner, 2026-12-27 (issue #190, as recorded in `feature.md`): a monthly and a
  daily Codex budget, both keys optional, a run needs room in both; $10 a month
  without the monthly key.
- Owner, 2026-12-27: the bug lane and the feature lane stay at one step at a
  time for both CLIs; `[agent]` is read from the settings file.
- Owner, 2026-12-24 (Q6 A of the Codex design): Codex runs headless.

## Next

For Cut:

- Order that fits: the `agent` column and Claude-only counting; the settings
  keys and the budget module; the runner's choice of limit and mode; the gate
  and the scheduler; the panes and the cost line.
- `b42-wire/src/agent.rs` maps refusals to `PlanWindowHeld`; the new refusals
  must join it. Its log lines say "plan window" and some drop the reason
  (`sched.rs`); the scenarios need the reason in the log.
- The board pane shows no limit today; its look test may need a new reference.
- The claim of `next` with a feature cap (ADR-0030) is not in
  `b42-wire/src/features.rs` in this branch, though arc42 describes it. The
  code is the fact.
- Whichever of #190 and F188 is built second joins the bug put first with the
  gate. The "needs F188" scenario cannot run before F188 is merged.

For the owner:

- The open points of the Shape handoff stand, SYS-45's cost line on the `runs`
  tab among them.
- Going back to a release from before F190 needs the new keys taken out of the
  settings file, or no run starts.
