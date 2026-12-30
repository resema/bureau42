# ADR-0063: The owner adopts an issue, and the text they took

- Status: proposed (ASSUMPTION until the owner approves the design)
- Requirements: StR-81, StR-82; SYS-150 to SYS-157; exception to SYS-1, SYS-16
- ASSUMPTION: everything below; the owner asked for the command, owner only,
  and for a later edit by others to count (issue #209)
- Replaces one consequence of
  [ADR-0001](ADR-0001-bugs-enter-as-github-issues.md), see below

## Context

ADR-0001 says: "Anyone who can open an issue on the repository can start
the lane; the label is the trigger." That no longer holds. Since PR #207
(issue #183) the label starts nothing on an issue someone else wrote, or
one that others edited. No ADR says so yet. The owner now wants to take
such an issue on, one at a time.

The design was made without the code of #207. What it says about #207 comes
from the issue text.

## Decision

1. **The label alone is not enough.** A `bug` or `feature` issue is recorded
   only if the owner wrote it and nobody else changed its title or body, or if
   the owner adopted it and nobody else changed them since. This replaces the
   quoted sentence of ADR-0001; the rest of ADR-0001 stands.
2. **An adoption is a row in Postgres**, written only by `b42 adopt`: the
   repository, the issue number, the title and body taken, and the time of the
   newest change GitHub showed with that text. Nothing on GitHub adopts.
3. **An adoption holds** while no change later than that time is by anyone but
   the owner. If the owner made no later change either, the current title and
   body must also equal the stored ones.
4. **Times and authors come from GitHub**, in the same answer as the text.
   The host's clock is not compared with them.
5. **One rule, one text.** Intake of both lanes applies the rule to the very
   text it records. A history that cannot be read completely, or a change
   whose author GitHub does not name, counts as a change by someone else.
6. **Recorded work keeps its copy.** Steps read the stored title and body, not
   the issue. `b42 adopt` replaces the copy only while no step has started on
   it.

## Alternatives

- **A label or comment on the issue.** Others, and a step with a GitHub login,
  could set it.
- **Open a new issue with the same text.** Needs no new rule, but loses the
  author's thread and the link a fix closes.
- **Compare the text only.** It cannot let the owner's own later edit pass, and
  misses a change that was taken back.
- **Compare times only.** Times have whole seconds, so a change in the second
  of the adoption would pass.

## Consequences

- A stranger's change ends the adoption even if it is undone, or the owner
  edits afterwards. Adopting again is the way back.
- What the author changes between the owner's reading and the command is
  adopted. The command prints what it took; a bug may start before it is read.
- There is no command to take an adoption back.
- A marker in an adopted body counts like one in the owner's (SYS-54).
- The rule limits what bureau42 hands to a step. It does not stop a step from
  reading the issue on GitHub itself (arc42 3).
