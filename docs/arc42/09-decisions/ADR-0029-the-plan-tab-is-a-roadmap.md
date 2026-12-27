# ADR-0029: The Plan tab is a roadmap in three panes

- Status: proposed (feature #149). The drawing is approved; every line marked
  `ASSUMPTION` is not confirmed by the owner
- Requirements: SYS-80, SYS-81, SYS-85 to SYS-89
- Replaces: the tree of ADR-0019 (row "G4 Q9 A"). Its keyboard regrouping
  stays.

## Context

The drawing has the roadmap on top, the selected feature and the plan chat
below it, and a requirement's window over the roadmap. The chat is `claude`,
a program of its own, so it needs its own herdr pane. The room beside and
above it is not one rectangle. The requirements are files in git; the window
must say whether they are fulfilled, which only Postgres knows.

## Decision

1. Three herdr panes: `roadmap` (`b42 plan`) on top, `plan-selected`
   (`b42 plan-selected`) and `plan-chat` below (`ASSUMPTION`: names).
2. The two `b42` panes are two processes. What they share (selected feature,
   focused requirement link, open requirement) is one row in Postgres. Both
   take the same keys through one key handler, so it does not matter which has
   the focus (`ASSUMPTION`).
3. The requirement's window is drawn by the `roadmap` pane, inside its own
   frame. The lower panes are not dimmed as in the drawing (`ASSUMPTION`).
4. Requirements are copied into Postgres by a daemon pass, and the panes read
   only Postgres. Git stays the source; the copy is rebuilt from it at any
   time. No step writes it.
5. The plan chat is started with the planning commands and the rule to change
   nothing before the owner's yes, as an appended system prompt
   (`ASSUMPTION`: `claude --append-system-prompt`). The rule is an
   instruction, not a permission.

## Not chosen

- One process for roadmap and selected feature: the chat would take the whole
  height on the right, unlike the drawing.
- Panes that read git or GitHub: each pane would need a token and a checkout,
  and would call GitHub on every reload.
- Loading requirements when a step ends: it misses what the owner edits on the
  branch or on the default branch.

## Consequences

- Good: the tab matches the drawing, and the look test can compare it.
- Bad: a selection reaches the other pane with a short delay.
- Bad: the copy lags git by up to one pass.
- Bad: issue titles and requirement texts are untrusted text that the chat can
  read, and nothing enforces the yes before a planning command.
- `ASSUMPTION`: keys do everything. Whether herdr passes clicks to a pane is
  unconfirmed, so clicks are not part of this decision.
