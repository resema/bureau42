# Handoff: Shape #190

## State

- `docs/features/190/feature.md` has the vision, assumptions, what is decided
  and nine acceptance scenarios.
- StR-51 to StR-53 and SYS-120 to SYS-128 are this feature's entries. Reused:
  SYS-15, SYS-28, SYS-29, SYS-37, SYS-38, SYS-45 and SYS-83. SYS-38 and SYS-37
  are narrowed once this merges; SYS-83 is not.
- This rerun made the owner's two corrections:
  - Codex has a monthly and a daily budget, both optional, and a run needs room
    in both. The monthly one is $10 without its key. Changed: StR-52, SYS-124,
    SYS-127 and the feature.
  - A bug put first holds runs only while its own step could start (SYS-122,
    the feature's list of what holds both CLIs). This is an assumption.
- The entries changed are drafts of this branch; none on `main` was edited.
- F188 and ADR-0043 are not in this branch and were not read.
- Earlier runs read in the code: every run passes `usage::guard` (`runner.rs`);
  the story scheduler also asks Claude's window before any story run
  (`Slots::take`, `crates/b42-feature/src/sched.rs`), so changing the runner
  alone is not enough. No step run records its CLI. Codex runs record tokens and
  a `plan_usage` of 0, and no dollars.
- No code, test or ADR changed. Nothing was built, run or tested.

## Assumptions

- ASSUMPTION: without `codex_daily_budget_usd` there is no daily limit.
- ASSUMPTION: days and months are calendar ones, in the host's time zone.
- ASSUMPTION: the owner enters the Codex prices per model; a Codex step must
  name a priced model, or it does not start.
- ASSUMPTION: a run that reported no tokens counts at its expected spend.
- ASSUMPTION: no fallback in either direction; only `[agent]` routes.
- ASSUMPTION: `story_cap` and Accept stay, and the cap counts both CLIs.
- ASSUMPTION: a story that only waits for a limit does not use up `story_cap`
  against the other CLI.
- ASSUMPTION: a feature that only waits for a limit counts against the feature
  cap of SYS-83.
- ASSUMPTION: a bug put first (F188, ADR-0043) holds runs of either CLI only
  while its own step could start, not while it waits for a full limit.
- ASSUMPTION: `B42_RUN_MODE` acts on Claude runs only; Codex runs are headless.
- ASSUMPTION: the $200 monthly budget of SYS-45 and the pu figures stay
  Claude's.
- ASSUMPTION: the cost line shows both limits.
- ASSUMPTION: #189 is merged first.

## Owner answers

- Owner, 2026-12-27 (issue #190): "I want to be able to use claude and codex in
  parallel in b42."
- Owner's answer recorded in issue #190, restored by the note on this rerun:
  "The Codex budget must be configurable per month as well as per day: both keys
  in the settings file, each optional, and a Codex run starts only while both
  have room."
- Owner, 2026-12-27 (same note): the OpenAI account has a limit of $10 per
  month; the keys are `codex_daily_budget_usd` and `codex_monthly_budget_usd`;
  without the monthly key the default is $10 per month.
- Owner, 2026-12-27 (same note): state as an assumption whether a bug put first
  holds Codex runs too, with the proposal used above.
- Owner, 2026-12-27 (earlier notes): the cost line is what `b42 cost --line`
  prints, and the `runs` tab has none; raise that SYS-45 still places it there.
  `[agent]` is read from the same file as the settings. The bug lane and the
  feature lane stay at one step at a time for both CLIs.

## Next

For the owner, at T1:

- No daily default: is that right? The other choice is a daily figure that
  applies without the key.
- The $10 budget does not guarantee that spend stays under $10. A run is not
  stopped midway, spend is computed from your prices, and other use of the key
  is not counted. A run that then hits the account's limit is a failed step,
  not a wait.
- A bug put first that waits for a full limit holds nothing of the other CLI.
  Confirm, and check it against F188 and ADR-0043.
- SYS-45 still says to show a one-line cost overview on the `runs` tab. You
  removed that line on 2026-12-24. SYS-45 is not edited here; it needs your word
  on how to correct it.
- Two features in `now` that wait for Claude's window stop a new feature from
  starting, also one whose Shape is routed to Codex. The other choice is to
  narrow SYS-83 so that they do not count.
- Codex runs have no interactive pane, typing or permission prompts. ADR-0009
  says every agent step is an interactive Claude session; your Q6 A of
  2026-12-24 makes Codex headless.
- You would have to enter the Codex prices yourself. bureau42 cannot read them
  from Codex, and this draft makes none up.
- No real Codex run has been recorded (`docs/design/codex-cli-adapter.md`,
  appendix B). The first one may show the adapter wrong, among other things on
  whether tokens are reported per turn.

For Design and Cut:

- Whichever of #190 and F188 is built second has to join the hold of a bug put
  first with the limit of its step's CLI. The "needs F188" scenario cannot run
  before F188 is merged.
- The runner picks a step's mode from `B42_RUN_MODE` alone (`spec.rs`,
  `runner.rs`). SYS-128 needs it to follow the adapter's `interactive`
  capability too, before the run gets a session id.
- The feature cap is built by #149's story `lane-order`, not by this feature.
  A run held by a Codex budget must undo a claim as a held window does
  (ADR-0030).
- Until #189 is merged, the code reads `[agent]` from `$B42_CONFIG` only
  (`crates/b42-agents/src/lib.rs`, whose module text says so too).
- Doc comments in `crates/b42-board/src/cost.rs`, `db.rs`, `lib.rs` and
  `crates/b42/src/main.rs` still call the cost line a line of the `runs` tab.
- `codex exec` reports tokens when a turn ends. The token budget of a step and
  the money budgets can therefore act only late on a Codex run.
- The settings file refuses unknown keys (`crates/b42-store/src/settings.rs`);
  `[agent]` and the new keys must pass it (#189).
- The design's slice S4 (record the agent, a limit per agent) is not built. S3's
  note that a rerun on another agent counts as the same input still holds.
- `b42 step follow` renders with Claude's decoder (same note); not in this
  feature.
- Code and requirements disagree, outside this feature: SYS-83 names a
  `feature_cap` in `bureau42.toml`, and no file under `crates/` has that name.
  The feature's text on runs at once describes the code.
