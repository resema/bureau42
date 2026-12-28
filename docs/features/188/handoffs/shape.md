# Handoff: Shape #188

## State

- Rerun after the Check step: the section intro in `system.md` now names
  SYS-116, not SYS-117, as what adds the list of bugs to the drawing that SYS-89
  names. No requirement entry, assumption or scenario changed.
- Wrote `docs/features/188/feature.md` (vision, assumptions, five demo
  scenarios).
- Added StR-41 and SYS-110 to SYS-117.
- Reused SYS-12, SYS-28, SYS-38 and SYS-86.
- Read the issue, the requirements, feature 149 with its story plan, and parts
  of the bug lane, feature lane, scheduler, usage guard and board code. No
  code, test or ADR changed. Nothing was run or tested.
- Today the bug lane takes a repository's open bugs by id, one agent step at a
  time (`crates/b42-wire/src/daemon.rs`). Bug, feature and story runs start from
  separate tasks, with no order between them.
- Today the Plan tab lists no bugs (`load_plan`, `crates/b42-board/src/db.rs`),
  and `crates/b42-board/src/plan.rs` is still the tree, not the roadmap of
  feature 149.

## Assumptions

- ASSUMPTION: `start` does not pass the plan-window guard; the bug goes first
  once a run may start.
- ASSUMPTION: while the bug's step is ready to start, no other agent run starts
  in any lane or repository; runs in flight finish.
- ASSUMPTION: no hold while the bug waits for CI.
- ASSUMPTION: one bug is first at a time; only agent steps count; a bug with
  none ahead is refused.
- ASSUMPTION: the Plan tab gets a list `bugs` below the milestone rows, and the
  key is `s`. It is built on feature 149's roadmap pane.

The full list is in `feature.md`.

## Owner answers

none

## Next

For the owner, at T1:

- The main guess: `start` waits for the plan window. It would not have started
  #183 earlier than the window allowed; it would only have made it go first.
  If it should pass the guard, SYS-112 and SYS-38 need a change.
- The second: everything else waits until the bug's step starts, also features
  in other repositories.
- The list of bugs is not in the approved roadmap drawing of feature 149.

For Design and Cut:

- The bug sweep reads its list once per lane run (`sweep` in `daemon.rs`), so a
  choice made during a long step must be seen before the next step starts, not
  only at the next lane run.
- The hold must sit where every run is judged, or bug, feature, scheduler and
  Accept starts can race it. `b42_store::usage::guard` takes one lock for all
  runs; this is a place to look at, not a checked design.
- A step started by hand (`b42 step run`) is also an agent run. Design says
  whether the hold covers it.
- The choice is live state: Postgres (SYS-12), so a migration (an `ask` path).
  `b42 demo reset` must clear it with the bug.
- The pane stories touch files that feature 149's stories `roadmap-tab` and
  `pane-actions` also touch; they should come after those.
