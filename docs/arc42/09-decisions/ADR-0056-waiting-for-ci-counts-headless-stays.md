# ADR-0056: A story waiting for CI counts; a headless step stays headless

- Status: proposed (`ASSUMPTION`: the owner accepts it with the design). Both
  points are the owner's (2026-12-28, #190)
- Amends decision 2 of
  [ADR-0055](ADR-0055-the-story-cap-bounds-runs-going-on.md) and decision 7 of
  [ADR-0054](ADR-0054-a-limit-and-run-mode-per-agent-cli.md)
- Requirements: StR-51, SYS-122, SYS-128
  ([system.md](../../requirements/system.md))

## Context

ADR-0055 decision 2 takes a `building` story out of the story cap when no run of
it goes on and the gate holds its Build. A story that has its green commit and
only waits for CI fits those words too, though it has no Build left to wait for.

ADR-0054 decision 7 says that ADR-0009 holds for a CLI with interactive
sessions. Read alone, it makes every Claude run interactive when `B42_RUN_MODE`
is `interactive`. ADR-0036 (proposed; on the default branch, not on this one)
makes the Claude step `decide` headless whatever that variable says.

## Decision

1. **Only a story that waits to Build is free of the cap.** It is `building`,
   has no green commit (`green_sha` empty), has no run going on, and the gate
   holds its Build for the limit of its CLI. A `building` story with a green
   commit, such as one waiting for CI, counts as before, also while that limit
   is full.
2. **A step that another decision makes headless stays headless**, on Claude
   too. `decide` (ADR-0036) is such a step. `B42_RUN_MODE` and the CLI's
   capability can only keep a run from being interactive; neither makes a
   headless step interactive.

The rest of ADR-0054 and ADR-0055 stands.

## Consequences

- Good: stories waiting for CI still bound how many story branches are begun.
- Good: ADR-0036 holds beside ADR-0054.
- Bad: stories waiting for CI on a full Claude window can fill the cap, and then
  a story routed to Codex does not start until one of them moves on.
- Bad: SYS-128 still reads "each Claude run as an interactive session". For a
  step such as `decide` this ADR says otherwise, until the requirement is
  reworded (`ASSUMPTION`: the owner or a later step does that).
