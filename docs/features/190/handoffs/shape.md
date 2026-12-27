# Handoff: Shape #190

## State

- Drafted `docs/features/190/feature.md`: vision, assumptions, what is decided,
  seven acceptance scenarios.
- Added StR-51 to StR-53 and SYS-120 to SYS-128. Reused SYS-15, SYS-28,
  SYS-29, SYS-37, SYS-38, SYS-45 and SYS-83. SYS-38 and SYS-37 are narrowed
  once this merges; SYS-83 is not.
- An earlier rerun fixed two findings of Check (SYS-124, and the note in
  `system.md` on which rules of SYS-38 are narrowed).
- This rerun fixed two more findings of Check. `B42_RUN_MODE` now acts on Claude
  runs only (SYS-128). A feature that waits for a limit counts against the
  feature cap (SYS-122, the vision).
- An earlier rerun applied the owner's two fixes. The cost line is what
  `b42 cost --line` prints (intent and SYS-127). `[agent]` is read from the
  same file as the settings. The one-step bug and feature lanes are now decided,
  no longer assumed.
- Read in the code: every run passes `usage::guard` (`runner.rs`); the story
  scheduler also asks Claude's window before any story run (`Slots::take`,
  `crates/b42-feature/src/sched.rs`), so changing the runner alone is not
  enough. No step run records its CLI. Codex runs record tokens and a
  `plan_usage` of 0, and no dollars.
- No code, test or ADR changed. Nothing was built, run or tested.

## Assumptions

- ASSUMPTION: the Codex limit is money per day, $10 unless
  `codex_daily_budget_usd` says otherwise, not a number of runs.
- ASSUMPTION: the owner enters the Codex prices per model; a Codex step must
  name a priced model, or it does not start.
- ASSUMPTION: a run that reported no tokens counts at its expected spend.
- ASSUMPTION: no fallback in either direction; only `[agent]` routes.
- ASSUMPTION: `story_cap` and Accept stay, and the cap counts both CLIs.
- ASSUMPTION: a story that only waits for a limit does not use up `story_cap`
  against the other CLI.
- ASSUMPTION: a feature that only waits for a limit counts against the feature
  cap of SYS-83.
- ASSUMPTION: `B42_RUN_MODE` acts on Claude runs only; Codex runs are headless.
- ASSUMPTION: the $200 monthly budget and the pu figures stay Claude's.
- ASSUMPTION: the cost line shows both limits.
- ASSUMPTION: #189 is merged first.

## Owner answers

- Owner, 2026-12-27 (issue #190): "I want to be able to use claude and codex in
  parallel in b42."
- Owner, 2026-12-27 (note on the rerun): the cost line is what
  `b42 cost --line` prints, the `runs` tab has none (removed 2026-12-24); raise
  that SYS-45 still places it on the tab.
- Owner, 2026-12-27 (same note): `[agent]` is read from the same file as the
  settings, `~/.config/bureau42/config.toml` or the file `$B42_CONFIG` names,
  as bug #189 asks. The bug lane and the feature lane stay at one step at a
  time for both CLIs.

## Next

For the owner, at T1:

- SYS-45 still says to show a one-line cost overview on the `runs` tab. You
  removed that line on 2026-12-24, and `docs/design/UI-board-in-herdr.md` and
  the layout code say so. SYS-45 is not edited here. It needs your word on how
  to correct it, for example a new SYS entry that deprecates that part.
- Is money per day the right limit, and is $10 the right default? The other
  choices were money per month and a number of runs at once.
- Two features in `now` that wait for Claude's window stop a new feature from
  starting, also one whose Shape is routed to Codex. The other choice is to
  narrow SYS-83 so that they do not count.
- Codex runs have no interactive pane, typing or permission prompts. ADR-0009
  says every agent step is an interactive Claude session; your Q6 A of
  2026-12-24 makes Codex headless. Amend ADR-0009 if you want that written
  there.
- You would have to enter the Codex prices yourself. bureau42 cannot read them
  from Codex, and this draft makes none up.
- No real Codex run has been recorded (`docs/design/codex-cli-adapter.md`,
  appendix B). The first one may show the adapter wrong, among other things on
  whether tokens are reported per turn.

For Design and Cut:

- The runner picks a step's mode from `B42_RUN_MODE` alone (`spec.rs`,
  `runner.rs`). SYS-128 needs it to follow the adapter's `interactive`
  capability too, before the run gets a session id.
- The feature cap is built by #149's story `lane-order`, not by this feature.
  A run held by the Codex budget must undo a claim as a held window does
  (ADR-0030).
- Until #189 is merged, the code reads `[agent]` from `$B42_CONFIG` only
  (`crates/b42-agents/src/lib.rs`, whose module text says so too).
- Doc comments in `crates/b42-board/src/cost.rs`, `db.rs`, `lib.rs` and
  `crates/b42/src/main.rs` still call the cost line a line of the `runs` tab.
- `codex exec` reports tokens when a turn ends. The token budget of a step and
  the money budget can therefore act only late on a Codex run.
- The settings file refuses unknown keys (`crates/b42-store/src/settings.rs`);
  `[agent]` and the new keys must pass it (#189).
- The design's slice S4 (record the agent, a limit per agent) is not built. S3's
  note that a rerun on another agent counts as the same input still holds.
- `b42 step follow` renders with Claude's decoder (same note); not in this
  feature.
- Code and requirements disagree, outside this feature: SYS-83 names a
  `feature_cap` in `bureau42.toml`, and no file under `crates/` has that name.
  The feature's text on runs at once describes the code.
