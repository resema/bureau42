# ADR-0069: A CLI that can do less runs with one fixed fallback

- Status: proposed (design of feature #230); amends
  [ADR-0009](ADR-0009-run-panes-are-interactive.md). Everything here is
  `ASSUMPTION` until the owner approves the design.
- Requirements: SYS-164 to SYS-168; narrows SYS-15, SYS-38, SYS-44, SYS-45

## Context

ADR-0009 makes every agent step an interactive session, and SYS-38 holds every
run by one plan window. A CLI may offer neither. Today an interactive run of
Codex fails, and Claude's window holds Codex runs. Today the pane manager also
takes "has a session id" to mean "interactive", which is wrong for a CLI that
chooses its own id.

## Decision

| The adapter lacks | The system does |
| --- | --- |
| interactive mode | runs headless; the run pane follows |
| permission prompts | allows every tool in the container; no item |
| usage readings | holds its runs by no window; records no plan usage |
| a chosen session id | records the id the CLI reports, or none |

- ADR-0009 holds for a CLI with an interactive mode only.
- "Usage readings" means the adapter can ask for the plan's usage on the host
  (`usage_query`). A report during a run (status line) is an optional extra of
  an interactive adapter.
- The runner decides the run mode once, from the wish and the capabilities,
  and stores it in the run's row. Pane, container runtime and runner read the
  stored mode, never the presence of a session id.
- A window is per agent: its own readings, runs, expected usage and limit
  hold. Without readings, a usage limit the CLI reports still makes that
  agent's runs wait.
- Plan usage that does not exist is null, never 0. Nothing is estimated.
- Token usage is no capability: every adapter reports it, for the step budget.
- The contract suite tests each fallback for the adapter that lacks the thing.

## Rejected

- Refusing to start a step the CLI cannot run fully: that is lock-in.
- One window for all runs: the plan of one vendor would hold another's.
- An estimated window for a CLI without readings: SYS-38 forbids estimates.

## Consequences

- A CLI without usage readings can spend without a bound of bureau42's until
  it reports a limit itself. Only the step budget and the timeout bound a run.
- A CLI without permission prompts never asks the owner. Its container and
  the limits on it (ADR-0038, ADR-0039) are the boundary.
  (F184 dropped by the owner, 2026-12-30; not built.)
- pu, dollar and budget figures are incomplete once such a CLI runs; the cost
  pane says so.
