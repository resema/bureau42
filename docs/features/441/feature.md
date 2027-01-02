# Run up to 2 bug steps at once per repository

A repository works on more than one bug at a time. Up to `bug_cap` bug agent
steps run side by side, so one long fix no longer keeps the next bug waiting.
The owner asked for it: "Feature, cap of 2" (2027-01-01, relayed by Claude,
issue #441).

Serves: StR-41, StR-151
Reuses: StR-41, SYS-38, SYS-64, SYS-110, SYS-112, SYS-114, SYS-115, SYS-171

## Assumptions

- ASSUMPTION: the default of `bug_cap` is 2 (marked so in issue #441; the
  owner's words are "cap of 2").
- ASSUMPTION: the key is `bug_cap` in the repository's `bureau42.toml`, read
  from its default branch like `story_cap`. A value that is not a whole number
  of at least 1 is refused, as for `story_cap`. `bug_cap = 1` gives one bug step
  at a time. That is stricter than today, where a merge or test-change run can
  start beside another bug step.
- ASSUMPTION: a bug agent step is any agent run of the bug lane: reproduce, fix,
  the run that merges the default branch into a bug branch, and the run that
  makes an approved test change. Each takes a bug slot and stays under
  `bug_cap`, whatever state its bug is in when it starts (`queued` and `green`
  included).
- ASSUMPTION: waiting for CI, the merge queue, an undo or the owner takes no bug
  slot.
- ASSUMPTION: the cap is per repository and separate from `story_cap`. There is
  no new cap over all repositories.
- ASSUMPTION: "counts against the daemon's pool" means that a step in flight
  keeps no connection of the pool for its length (#423), and that the pool's
  size stays as it is.
- ASSUMPTION: "at once" means by the daemon's next pass, not within the command
  `b42 bug start`.
- ASSUMPTION: while a bug slot is free, a bug put first with its step ready
  holds feature runs (stories, Shape, Accept) as well as other bugs' runs, even
  while another bug step of its repository is running, so that no feature run
  takes the plan window before it (SYS-226).
- ASSUMPTION: when both slots are taken, a bug put first waits for the first one
  to free and stops no step in flight. What it holds meanwhile is decided, not
  assumed: only other bugs' runs, not feature runs (stories, Shape, Accept).
  (Owner, 2027-01-02, relayed by Claude; #442; ADR-0043 as amended by PR #451.)
- ASSUMPTION: ADR-0043 changes with this feature. Its exception for feature runs
  applies once all bug slots of the repository are taken, no longer as soon as
  one run of the repository is `running`.
- ASSUMPTION: a free slot goes to the bug put first, else to the oldest recorded
  bug with a step due.
- ASSUMPTION: lowering `bug_cap` stops no step in flight.
- ASSUMPTION: a manual `b42 step run` is outside the cap.

## Acceptance demo

Scenario: Two bugs at once

- Given a repository without `bug_cap` and three new `bug` issues
- When the daemon passes while the plan window has room
- Then two reproduce runs are `running` at once and the third bug is `recorded`

Scenario: A slot frees

- Given two bug steps running and a third bug with a step due
- When one of the two steps ends while the other goes on
- Then the third bug's step starts by the daemon's next pass

Scenario: A bug put first takes the free slot

- Given one bug step running, then `b42 pause`, then two new `bug` issues
- When both are `recorded`, run `b42 bug start` on the newer, then `b42 resume`
- Then the newer's step starts beside the first, and the older stays `recorded`

Scenario: A free slot: the bug put first goes before features

- Given one bug step running, then `b42 pause`, a ready story and a new bug
- When you run `b42 bug start` on the new bug, then `b42 resume`
- Then the new bug's reproduce run is recorded before any story run

Scenario: No free slot: features go on

- Given two bug steps running, a ready story and a third, `recorded` bug
- When you run `b42 bug start` on it while the plan window has room
- Then the story's run starts and the board still names the third bug as first

Scenario: A cap of one

- Given `bug_cap = 1` in `bureau42.toml` and two new `bug` issues
- When the daemon passes
- Then one reproduce run is `running` and the other bug waits for it
