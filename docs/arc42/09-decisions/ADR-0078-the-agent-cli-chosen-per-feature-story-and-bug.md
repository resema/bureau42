# ADR-0078: The agent CLI chosen per feature, story and bug

- Status: accepted, owner 2027-01-01
- Builds on [ADR-0054](ADR-0054-a-limit-and-run-mode-per-agent-cli.md); adds a
  choice per piece of work to the choice per step of
  [ADR-0016](ADR-0016-agent-cli-adapter-seam.md). `decide` stays as
  [ADR-0035](ADR-0035-auto-mode-rules-and-a-restricted-deciding-run.md) has it.
- Requirements: StR-141, SYS-210 to SYS-215
  ([system.md](../../requirements/system.md))

## Context

The agent CLI of a run was chosen per step, in the host's settings file: Q4 A
of the [Codex design](../../design/codex-cli-adapter.md) and ADR-0016. One
file holds for every piece of work.

On 2027-01-01 a global `default = "codex"` with one plan run per 5 h held
every run while the Claude plan was at 0 %. The owner asked that every story,
feature or idea can be run on one of the CLIs, configurable per run.

## Decision

1. **The choice is stored in Postgres** on the feature (in any state, `idea`
   too), on the story and on the bug. A story takes its own choice, else its
   feature's. Without a choice the per step settings hold unchanged. A model or
   effort the step's settings name for another agent is dropped.
2. **It is set from the CLI** (`--agent` on a new idea and on a release,
   `b42 feature agent`, `b42 bug agent`) **and from the Plan tab** (key `a`).
   The Plan tab stores only that choice.
3. **A run waits on the chosen agent** when that agent is at its own limit:
   Claude's plan window, a plan's runs per window, or a money budget. It never
   falls back to another CLI.
4. **`decide` stays on Claude** whatever is chosen (ADR-0035 point 6).

`ASSUMPTION`: the database checks list the three known CLIs (`claude`,
`codex`, `kimi`); a new CLI adds a migration.

`ASSUMPTION`: the Plan tab selects features and bugs, no story, so `a` cycles
those two. A story's choice is set by the command and shown on its card.

## Consequences

- Good: one piece of work can use Claude while another uses Codex or Kimi,
  without a change of settings or a restart.
- Good: a full plan holds only the work that chose it.
- Bad: every known adapter is built at start, and `[agent.login]` applies to
  each, used by the settings or not.
- Bad: a billed CLI chosen at run time without a price is not refused at
  start. Its runs wait and say why.
- Bad: `b42 bug start` does not name the limit of another CLI than Claude
  (`ASSUMPTION`).
- `step_runs` already records the agent of each run.
