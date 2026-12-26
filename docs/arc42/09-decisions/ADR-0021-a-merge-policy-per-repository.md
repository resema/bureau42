# ADR-0021: A merge policy per repository

- Status: accepted (owner, 2026-12-26, G5 design Q2 A)
- Requirements: SYS-62, SYS-63
- Widens: ADR-0002 (merge on proof for the demo project only)

## Context

ADR-0002 lets a bug merge on its CI proof "for the demo project only until the
owner widens it per repository". G5 points bureau42 at its own repository,
where a change could loosen the very rules that judge it.

## Decision

The owner: green CI merges, protected paths ask the owner.

1. A repository's `bureau42.toml` names protected paths in `ask`, next to
   `never`, and the checks that must succeed in `checks`. Both are read from
   the default branch only. `never` wins over `ask`.
2. The merge queue enforces both, for every pull request of every lane, so
   that nothing enters the default branch around it.
3. A pull request that touches an `ask` path waits as one Inbox item: approve,
   send back (with a note, which becomes the step's new input) or drop. An
   approval holds for the protected files' content, not for a commit.
4. A merge changes nothing that runs; a deploy needs its own answer (G5.Q4).

This widens ADR-0002 to bureau42's own repository, for every lane, once the
repository is registered with this file.

## Consequences

- `ASSUMPTION`: the list of protected paths in this repository's
  `bureau42.toml`; the owner has not confirmed each entry.
- `ASSUMPTION`: a glob cannot tell a dependency change from another edit of a
  `Cargo.toml`, so every such edit asks.
- Required checks hold on the branches `bug/`, `story/` and `accept/`, whose
  pushes run CI whatever they change; other branches are judged as before.
- A change that needs a new file of the proof rules or of the isolation must
  add it to `ask`; nothing checks that the list is complete.
