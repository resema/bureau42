# ADR-0007: The slice plan is a `slices.toml` in the design pull request

- Status: accepted (owner, 2026-12-23, G2 design Q5)
- Requirements: [SYS-22](../../requirements/system.md#sys-22-cut),
  [SYS-24](../../requirements/system.md#sys-24-design-pull-request-merge)

Names: see [ADR-0020](ADR-0020-names-levels-and-ids.md)
(slice is now story, product goal is now milestone).

- Amended (ADR-0020, SYS-58, SYS-59): the file is `stories.toml`, and each
  story also has `n` (its number, never reused) and `builds` (the SYS it
  builds). Both are loaded into Postgres.

## Context

Cut produces the slices of a feature and the DAG between them. G3 builds
from it. The plan is a design artefact the owner reviews at T2, while the
state of each slice is live state (owner decision 2).

## Decision

Cut writes `docs/features/<issue>/slices.toml` into the design pull request.
Each slice has `id`, `title`, `after` (ids), `paths` (globs it may touch) and
`spec` (an outline). When the pull request merges, the daemon loads it into
Postgres. From then on, slice state lives only in Postgres, and the file is
never updated with progress.

## Consequences

- The plan is reviewable in the pull request, and the daemon reads it without
  parsing prose.
- T2's auto-pass rule (decision 5) can check `paths` against `never:`
  without an agent.
- A plan changed after the merge needs a new pull request. G2 does not
  provide one; G3 decides if it needs it.
