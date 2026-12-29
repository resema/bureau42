# ADR-0036: The deciding run of auto mode is headless

- Status: proposed (`ASSUMPTION`, all of it)
- Requirements: [SYS-29](../../requirements/system.md#sys-29-runs-tab),
  SYS-92, SYS-93
- Design: [feature 179](../../features/179/feature.md)
- Amends: [ADR-0009](ADR-0009-run-panes-are-interactive.md), for the step
  `decide` only; point 6 of
  [ADR-0035](ADR-0035-auto-mode-rules-and-a-restricted-deciding-run.md),
  which this completes
- Records: [ADR-0033](ADR-0033-auto-mode-answers-within-fixed-rules.md) is
  superseded by ADR-0035

## Context

ADR-0009 says every agent step runs as an interactive Claude session in its
container, attached to its run pane. ADR-0035 point 6 runs the step `decide`
in print mode and did not name this as an exception.

An interactive session does not fit that run:

- A call that would ask becomes a permission item (ADR-0010). Auto mode decides
  permission items, so a deciding run would raise work for further deciding
  runs, or wait for the owner who is away.
- The owner can type into it. The proposal would then rest on more than the
  restricted command and the pack.

## Decision

1. **`decide` is an exception to ADR-0009.** It runs headless (print mode),
   whatever `B42_RUN_MODE` says. A call that would ask is refused, so it raises
   no permission item. It takes no typed input.
2. **It has a run pane all the same** (SYS-29). The pane follows the run's
   transcript (`b42 step follow`), as for every headless run, and closes 10
   minutes after the run ends. The transcript stays in `runs/<id>`.
3. All other steps stay as ADR-0009 says.

## Consequences

- The owner can watch a decision being made and cannot steer it. To decide
  themselves they answer the item; the first answer wins (SYS-10).
- Up to 3 deciding runs at a time put up to 3 more panes on the Runs tab.
- ADR-0033 must not be read as current. Its point 6, that a headless run has no
  reach, is false; ADR-0035 point 6 holds instead. Its file still says
  `proposed`, because a design step only adds ADRs.
