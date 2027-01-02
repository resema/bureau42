# ADR-0009: Run panes are interactive

- Status: accepted (owner, 2026-12-23, UI design Q1 A, PR #29); amends
  [ADR-0005](ADR-0005-shape-is-one-agent-step.md)
- Amended by [ADR-0010](ADR-0010-run-permissions-in-the-inbox.md)
- Amended by [ADR-0079](ADR-0079-live-chat-for-every-agent.md)
- Requirements: [SYS-29](../../requirements/system.md#sys-29-runs-tab),
  [SYS-9](../../requirements/system.md#sys-9-rerun-only-with-new-input)

## Context

ADR-0005 makes Shape one agent step with no chat, and the G2 UI design (Q3)
showed runs in read-only follow panes. On the board canvas the owner asked
for the run panes to be real chat windows that can be typed into "if
wanted" (UI design Q1, 2026-12-23).

## Decision

- Every agent step runs as an interactive Claude session in its container,
  attached to its `run-<id>` pane on the Runs tab. herdr sees it as an agent:
  working, blocked or done.
- A step still runs to its end on its own: it commits and exits without
  waiting for anyone. Typing into it is optional.
- What the owner types is kept in the run's transcript. A run that received
  typed input counts as having new input (SYS-9), and it is not reproducible
  from its recorded input alone.
- ASSUMPTION: the runner keeps the headless path for tests in CI and adds the
  interactive path for real runs.

## Consequences

- ADR-0005 stands for what Shape receives and writes. Its "no chat" now means
  "no chat needed": the owner may still talk to a running step.
- Typing into a run is a touch that SYS-26 does not count: it counts Inbox
  items only. The board should mark a run that was typed into, so these
  touches stay visible.
- SYS-29 says "follow pane". Its text changes to "run pane" in slice U8,
  which builds this; until then the code is the fact.
- The runner changes in U8: an attached terminal instead of a captured stream,
  and a way to read the result when the session exits.
