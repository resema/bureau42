# Start a chosen bug first

The owner says which bug bureau42 works on next, with `b42 bug start <issue>`
or with a key on the bug in the Plan tab. That bug's next step starts before any
other bug's and before the feature lanes' next steps. The board names the bug
until that step has started. The plan window still applies.

Serves: StR-41
Reuses: SYS-12, SYS-28, SYS-38, SYS-86

## Assumptions

The plan window and the other lanes:

- ASSUMPTION: `start` does not pass the plan-window guard (`GUARD_SHARE`, 85 %,
  or `usage_limit_percent`). The bug goes first once the window allows a run.
  SYS-38 is an owner decision and the issue does not lift it. An owner who
  cannot wait can still raise `usage_limit_percent` (SYS-38).
- ASSUMPTION: a deploy hold and a usage limit that was hit apply as before.
- ASSUMPTION: `start` holds back, and does not only order the bugs: while the
  bug's next step is ready to start, no other agent run starts, of no bug and no
  feature (stories, checks and Accept included), in any repository. Ordering
  alone would let another lane take the room first.
- ASSUMPTION: runs in flight finish and are never stopped. The merge queue and
  steps without an agent run go on.
- ASSUMPTION: a bug step of the same repository that already runs finishes
  first, as the bug lane runs one step at a time.
- ASSUMPTION: the hold applies only while the step can start. While the bug
  waits for CI (`reproducing`), others start as usual; the bug stays first and
  holds again once its fix step is ready.
- ASSUMPTION (owner, 2027-01-01, #442): while the bug waits only for another
  bug's running step of its repository, the runs of features (stories, checks
  and Accept included) start. The runs of other bugs stay held.

Which bug can be started:

- ASSUMPTION: "its next step" is one agent run: reproduce for a `recorded` bug,
  fix for a `reproducing` or `red` bug. A bug that has both ahead is first for
  one of them only, the next to start.
- ASSUMPTION: a bug that is `fixing`, `green`, `queued`, `done`, dropped, in an
  `exception` or whose step is running is refused, with the reason. An exception
  is answered in the Inbox first.
- ASSUMPTION: an issue that is not yet recorded as a bug is refused; intake
  takes up to 30 s (SYS-1).
- ASSUMPTION: `<issue>` is the issue number, not the row id that `b42 bug show`
  takes. `--repo` chooses when two repositories have that number.
- ASSUMPTION: one bug is first at a time, over all repositories. Starting
  another replaces it; starting the same one again changes nothing.
- ASSUMPTION: there is no command to take the choice back, only replacing it.
- ASSUMPTION: the choice also ends when the bug can start no step any more
  (closed as green already, dropped, exception), and when its step fails to
  start for another reason than a wait. The daemon log says so.

The board and the Plan tab:

- ASSUMPTION: "the board" is the `b42 board` pane (SYS-28). It shows one line
  with the bug and what it waits for.
- ASSUMPTION: the Plan tab lists no bugs today: it loads milestones, features
  and stories only (`load_plan`, `crates/b42-board/src/db.rs`). Bugs appear in a
  new list `bugs` below the milestone rows, with number, title and state, for
  every bug that is not done or dropped. It is not one of the roadmap columns.
- ASSUMPTION: the key is `s`; `j`/`k` reach the bugs. The key is free in the
  pane today and in the keys of feature 149.
- ASSUMPTION: the pane's part is built on the roadmap pane of feature 149, which
  is not built yet. The command does not wait for it.
- ASSUMPTION: the list departs from the approved drawing of feature 149
  (SYS-89), so the look test's reference changes. It also narrows that feature's
  assumption that bugs are not on the roadmap.
- ASSUMPTION: the key acts at once, without a question, like the command.
- ASSUMPTION: the plan chat is told `b42 bug start` and, as for every command
  that changes something, runs it only after the owner's yes (SYS-86).

## Acceptance demo

Scenario: first from the command line

- Given recorded bugs #1 and #2, a story ready to build and no run yet
- When the owner runs `b42 bug start 2` and the daemon makes its passes
- Then the first run that starts is the reproduce step of bug #2

Scenario: the plan window still holds

- Given recorded bugs #1 and #2 and plan usage at 90 %
- When the owner runs `b42 bug start 2`
- Then it says that #2 is first and waits for the plan window, and no run starts
- And once usage is 10 %, the first run is the reproduce step of bug #2

Scenario: the board names it until it starts

- Given bug #2 was put first and no run may start yet
- When the owner looks at `b42 board`, then lets the step of #2 start
- Then the board names #2 as first, and after the start it no longer does

Scenario: a key in the Plan tab

- Given the Plan tab and recorded bugs #1 and #2
- When the owner selects #2 in the list `bugs` and presses `s`
- Then #2 is first, as after `b42 bug start 2`

Scenario: another bug's step runs

- Given a step of bug #1 is running, bug #2 of the same repository and a story
  ready to build
- When the owner runs `b42 bug start 2` and the daemon makes its passes
- Then the story's run starts, and #2 stays first
- And once the step of #1 has ended, no run starts before the step of #2

Scenario: a finished bug is refused

- Given bug #1 is done
- When the owner runs `b42 bug start 1`
- Then it says that #1 is done, and nothing changes
