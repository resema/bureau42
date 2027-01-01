# An agent CLI per piece of work

The owner chooses `claude`, `codex` or `kimi` for a feature, a story or a bug.
Without a choice the host's settings per step hold as before.

Serves: StR-141
Reuses: StR-51, StR-133, SYS-122, SYS-168

## Assumptions

- ASSUMPTION. The database checks list the three known CLIs; a new CLI adds a
  migration.
- ASSUMPTION. The Plan tab selects no story, so its key `a` acts on a feature
  or a bug. A story's choice is set by `b42 feature agent`.
- ASSUMPTION. `b42 bug start` does not name the limit of another CLI than
  Claude.

## Acceptance demo

Scenario: One feature on Codex

- Given the settings route every step to Claude
- When the owner chooses `codex` for one feature
- Then its runs start on Codex and the other features' on Claude

Scenario: The chosen plan is full

- Given a feature that chose Codex on a plan with no run left
- When its next run is due
- Then it waits with Codex's reason, also while Claude has room

Scenario: A story of its own

- Given a feature that chose `kimi` and its story 2 that chose `claude`
- When story 2 is built
- Then it runs on Claude and the other stories on Kimi
