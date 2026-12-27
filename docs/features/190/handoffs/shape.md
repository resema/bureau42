# Handoff: Shape #190

## State

- Drafted `docs/features/190/feature.md`: vision, assumptions, six acceptance
  scenarios.
- Added StR-51 to StR-53 and SYS-120 to SYS-127. Reused SYS-15, SYS-28,
  SYS-37, SYS-38 and SYS-45. SYS-38 and SYS-37 are narrowed once this merges.
- Rerun after the Check step, both findings fixed. SYS-124 now counts expected
  spend only while a Codex run is in flight. The note in `system.md` narrows
  only SYS-38's rules on the plan window, unreadable usage and a hit usage
  limit; a settings file that is not valid still stops Claude and Codex runs.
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
- ASSUMPTION: runs at once stay as they are and count both CLIs together.
- ASSUMPTION: a story that only waits for a limit does not use up `story_cap`
  against the other CLI.
- ASSUMPTION: the $200 monthly budget and the pu figures stay Claude's.
- ASSUMPTION: #189 is merged first.

## Owner answers

- Owner, 2026-12-27 (issue #190): "I want to be able to use claude and codex in
  parallel in b42."
- No owner answer on the rerun; its note carried the two findings of Check.

## Next

For the owner, at T1:

- Is money per day the right limit, and is $10 the right default? The other
  choices were money per month and a number of runs at once.
- You would have to enter the Codex prices yourself. bureau42 cannot read them
  from Codex, and this draft makes none up.
- The bug lane and the feature lane run one step at a time per repository. A
  long Claude step there still makes a Codex step of the same lane wait. If that
  is not what you mean by "in parallel", say so; it is a larger change.
- No real Codex run has been recorded (`docs/design/codex-cli-adapter.md`,
  appendix B). The first one may show the adapter wrong, among other things on
  whether tokens are reported per turn.

For Design and Cut:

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
  The assumption on runs at once describes the code.
