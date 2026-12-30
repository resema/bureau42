# ADR-0055: The story cap bounds runs; a story waiting for a limit is free

- Status: proposed (`ASSUMPTION`: the owner accepts it with the design)
- Amends decision 3 of
  [ADR-0013](ADR-0013-slice-prs-from-main-and-dag-scheduling.md)
- Adds to [ADR-0054](ADR-0054-a-limit-and-run-mode-per-agent-cli.md), which
  names only the usage guard (decision 4) of ADR-0013 as narrowed
- Requirements: StR-51, SYS-122; narrows SYS-37
  ([system.md](../../requirements/system.md))

## Context

ADR-0013 decision 3 lets at most 3 stories build at once per repository. A
story in `building` holds its place also while no run of it goes on. With one
limit for every run this cost nothing: while the plan window was full, no other
story could start either.

With a limit per agent CLI (ADR-0054), three stories that wait for a full
Claude window would hold every place, and a story routed to Codex would not
start although Codex has room.

## Decision

All of this is `ASSUMPTION`.

1. **The cap bounds story runs going on.** No more than `story_cap` (3 by
   default) story runs go on at once in a repository, both CLIs together.
2. **A story that only waits for a full limit does not count.** That is a
   `building` story with no run going on whose Build the gate holds for the
   limit of its CLI. So more than `story_cap` stories can be begun and be in
   `building`.
3. Every other story counts as before. A deploy's hold and the rest of
   ADR-0013 stand, also that the cap holds across passes and features.

Bug #258 (2026-12-30) widens decision 2 (`ASSUMPTION` until the owner merges
the fix): a `building` story with no green commit and no run going on does not
count, whatever it waits for: a retry, the owner, the plan window or a limit.

## Options considered

| Option | Means |
| --- | --- |
| **A. A waiting story is free (chosen)** | Runs stay capped |
| B. Keep the cap on begun stories | A full limit stops the other CLI's work |
| C. A cap per CLI | Up to twice the runs at once; a second setting |

## Consequences

- Good: a full limit of one CLI stops no story routed to the other.
- Good: the runs at once, and so the load on the host, stay as capped.
- Bad: more story branches can be open at once than the cap.
- Bad: when a limit frees up, the waiting stories start `story_cap` at a time,
  so some wait for a free place.
