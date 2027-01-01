# ADR-0043: A bug put first holds every other run at its reservation

- Status: proposed (feature #188). The intent is approved; every line marked
  `ASSUMPTION` is not confirmed by the owner
- Requirements: StR-41; SYS-12, SYS-28, SYS-38, SYS-86

## Context

The owner wants one bug's next step to start before any other bug's and before
the feature lanes' next steps. Runs are started by several parties that do not
know each other: one bug lane per repository, the feature lane, the story
scheduler and the Accept lane. All of them go through `run_step`, which records
a run in one transaction under the plan window's lock. An order inside the bug
lane alone would let a feature step take the room first.

## Decision

1. The choice is one row in Postgres (table `bug_first`, `ASSUMPTION`: name):
   the bug and when it was chosen. There is at most one, over all repositories
   (`ASSUMPTION`).
2. The choice **holds** while the bug can start a step now: it is `recorded` or
   `red`, so its next tick starts a run, and it has no run `running`. This is
   read from `bugs` and `step_runs` each time and not stored, so a row left
   over from a finished bug holds nothing (`ASSUMPTION`). While another bug of
   its repository has a run `running`, it holds the runs of other bugs only,
   not those of features (`ASSUMPTION`, owner 2027-01-01, #442).
3. While it holds, `run_step` records no run other than the reproduce or fix
   run of that bug. It checks before cloning and again in the reservation
   transaction, beside the deploy hold. A refusal is a wait like the plan
   window's (`PlanWindowHeld`): no failed run, no rerun, no Inbox item
   (`ASSUMPTION`).
4. Recording the run of the chosen bug deletes the choice in the same
   transaction. That is what "its step has started" means (`ASSUMPTION`).
5. Setting the choice takes the plan window's lock, as setting a deploy hold
   does, so no other run is recorded after `b42 bug start` has returned.
6. The plan window, the deploy hold and a hit usage limit are judged as before,
   also for the chosen bug (`ASSUMPTION`: `start` does not pass SYS-38).
7. A choice that can never start is deleted: the bug is `done` or in
   `exception`, or the tick that should start its step fails for another reason
   than a wait (`ASSUMPTION`).

## Not chosen

- Only ordering the bug lane: another repository's lane or a feature step can
  take the free window first.
- Each lane asking before it ticks: five places to keep in step, and a gap
  between the question and the reservation.
- A priority column on `bugs` and a general run queue: the owner asked for one
  bug first, and there is no central scheduler of runs to sort.
- Stopping runs in flight: their usage would be lost (SYS-38 lets them finish).

## Consequences

- Good: one rule in one place covers every lane, and lanes added later.
- Good: no state of a bug, feature or story changes, so dropping the choice is
  deleting one row.
- Bad: while the bug waits for the window, nothing else starts anywhere
  (`ASSUMPTION`: accepted).
- While it waits for another bug step of its repository to end, features go on
  and may use the room of the window before the bug does (`ASSUMPTION`).
- Bad: a first run that hits the usage limit or fails is no longer first when
  it runs again.
- Bad: a passing fault before the run, as GitHub being down, drops the choice.
  The owner has to give it again.
- Extends ADR-0028 and ADR-0030, which leave bugs outside the owner's order.
  Neither is replaced.
