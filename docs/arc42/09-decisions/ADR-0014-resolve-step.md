# ADR-0014: A slice conflict gets Rebase once, Resolve once, then an exception

- Status: accepted (owner, 2026-12-24: G3 design Q4 as recommended, A)
- Requirements: SYS-40

## Context

Parallel slice PRs can conflict with each other when the queue merges them,
even though Cut keeps sibling `paths` apart. G2 handles the same case for
design PRs with one Rebase step (ADR-0008): an agent merges the default
branch in. A textual merge usually needs no more.

## Decision

A queue conflict on a slice PR gets Rebase, a merge of `main` as in G2. If CI
is then red, or Rebase fails, a **Resolve** step runs once. Resolve is a
playbook (`resolve.md`) with a fresh session. It gets only the two diffs, both
slice specs and the failing output. Its result goes through CI again. A
second failure is an Inbox exception (SYS-9), as in G1 and G2. A rerun needs
new input (the failure text); identical reruns are refused (principle 7).
Resolve uses Sonnet at medium effort with a token budget and a wall timeout
(`ASSUMPTION`: as Test and Build).

Amended (owner, 2026-12-24, G3 B3): the Rebase of a slice PR is the merge
queue's own update of the branch with `main`; it needs no agent, so there is no
Rebase run for a slice. "Rebase fails" is the queue's "conflict with main",
"CI red" is a failing check after that update; both start Resolve.

## Options considered

| Option | Means |
| --- | --- |
| **A. Rebase once, Resolve once, then an exception (decided)** | An agent only where the merge is not textual |
| B. Resolve only | One agent for all conflicts; pays an agent for textual merges |
| C. Exception at once | No agent; every conflict costs the owner a touch |

## Consequences

- Good: most conflicts cost a cheap Rebase; the owner hears of the rest.
- Bad: a conflict that Resolve cannot fix costs two runs before the owner is
  asked.
- Open: count path rejections and Resolve runs to see whether Cut keeps
  siblings apart.
