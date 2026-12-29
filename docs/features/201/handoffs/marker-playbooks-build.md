# Handoff: Build 201/marker-playbooks

## State

- The handoff instruction of `accept.md`, `build.md`, `cut.md`, `design.md`,
  `fix.md`, `rebase.md`, `reproduce.md`, `resolve.md` and `test.md` now says:
  mark each question the owner must decide as a list item in `## Next` that
  starts with `QUESTION:`; other notes are not asked.
- `playbooks/README.md` states the same rule once.
- `shape.md` and `check.md` are unchanged.
- No test file was changed.

## Assumptions

- ASSUMPTION: `check.md` needs no marker, as it writes no handoff.
- ASSUMPTION: the CI output given to this step holds only the end of the
  Postgres log and names no failure beyond the listed failing test.

## Owner answers

none

## Next

- A new playbook with a handoff must tell the marker too; the test reads every
  `playbooks/*.md`.
