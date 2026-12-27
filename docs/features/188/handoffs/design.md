# Design #188: handoff

## State

- arc42 sections 5, 6 and 8 and ADR-0043 hold the architecture (a bug put
  first holds every other run at its reservation). Sections 3, 4, 7 and 9 need
  no other change. No code, requirement, story or `feature.md` changed.
- Core of the design: one row `bug_first`; one rule in `b42-store`; `run_step`
  refuses other runs beside the deploy hold, as a wait the lanes already
  handle; recording the chosen bug's run deletes the row in the same
  transaction.
- Corrected after the Check step: an unknown or unreadable plan usage is now a
  wait of its own, as `usage::guard` refuses every run then. An error while
  judging the window is a wait too, and a window full only because of runs in
  flight names no reset time.
- Read in the code, decided from reading only, nothing run.
- Code and docs disagree with F149's plan in one place each, so build on the
  code: the Plan tab is still the old tree (`load_plan`, `plan.rs`), and
  `b42-wire/src/features.rs` still ticks every feature in id order. Its
  commands (`park`, `release`) and migration 0042 exist.

## Assumptions

- ASSUMPTION: `start` does not pass the plan window, the deploy hold or a hit
  usage limit.
- ASSUMPTION: it holds every other agent run, in all repositories, while the
  bug's next step can start; also while another bug step of its repository is
  still running.
- ASSUMPTION: "can start" is `recorded` or `red` with no run `running`; "has
  started" is the run row being recorded, even if its container then fails.
- ASSUMPTION: a run that hits the usage limit or fails is not first again.
- ASSUMPTION: any non-wait error of the tick that should start the step drops
  the choice, a GitHub outage included.
- ASSUMPTION: the chosen bug is ticked before intake, so that a failing intake
  cannot leave all runs held.
- ASSUMPTION: the command does not read the plan usage itself; it can answer
  "not known yet" just before the daemon reads it and starts the step.
- ASSUMPTION: the Plan tab lists no bugs today; a list `bugs` below the
  milestone rows gets them, with a new `plan_view.bug_id`, and `s` chooses.
- ASSUMPTION: the board's line sits under its tabs and shows only while there
  is a choice; `b42 board --demo` stays as it is.
- ASSUMPTION: a manual `b42 step run` is held too.
- ASSUMPTION: all names (`bug_first`, `first.rs`, `plan_view.bug_id`).

## Owner answers

none

## Next

Two points for the owner before the plan is approved; this step may not change
`stories.toml`:

- The stories `chat-command`, `plan-bugs` and so `start-key` need F149's
  `chat-prompt`, `roadmap-tab` and `pane-actions`, which are not in the code.
  Their `after` lists cannot hold them back. Approve the plan only once those
  are merged, or cut the three stories later (`ASSUMPTION`: either works).
- The spec of story `first-rule` still says "no window wait without a current
  reading". It must follow arc42 05 "What it waits for" instead: an unknown or
  unreadable usage is a wait, and its tests cover both.

Also:

- The command, the hold and the board line do not depend on F149.
- Tests of the hold need the real `run_step` with a fake container runtime; the
  lanes' fake `StepRunner` never reaches the reservation.
- The owner may want to check one consequence: while the chosen bug waits, for
  the window, for a usage that cannot be read or for another bug step of its
  repository, nothing else starts anywhere.
