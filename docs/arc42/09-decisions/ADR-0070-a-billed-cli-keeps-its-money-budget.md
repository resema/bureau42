# ADR-0070: A billed CLI keeps its money budget

- Status: proposed (design of feature #230). Everything here is `ASSUMPTION`
  until the owner approves the design.
- Replaces in [ADR-0069](ADR-0069-fallbacks-of-a-lacking-cli.md): the row
  "usage readings", the rules on windows and on what is estimated, and the
  consequences on spending and on pu and dollar figures. The rest stands.
- Amends ADR-0054 (a limit and run mode per agent CLI, feature #190), point 1:
  a CLI may have neither a plan window nor a money budget.
- Extends [ADR-0068](ADR-0068-adapters-are-found-by-name.md), point 1: billed
  per token is one of the facts an adapter declares.
- Requirements: SYS-166, read with SYS-124, SYS-125 and SYS-127 (feature #190)

## Context

ADR-0054 says: "The adapter says how it is limited. A capability, billed per
token or not, picks the limit: the plan window, or a money budget." Codex is
limited by a money budget. ADR-0069 knows only usage readings of a plan, so it
leaves Codex with no bound, no dollars and no window.

ADR-0054, SYS-124, SYS-125 and SYS-127 were not in the clone this was decided
from. They are known here only as the design check quoted or summed them up.

## Decision

Two facts of the adapter pick the limit. Billed per token is asked first.

| Billed per token | Usage readings | Limit of its runs |
| --- | --- | --- |
| yes | not used | the money budget of feature #190 |
| no | yes | its own plan window |
| no | no | neither |

- A billed CLI keeps all that feature #190 builds: the hold on its budget, the
  dollars of each run (the expected spend when a run reports no tokens) and its
  spend in the cost pane. It has no plan window, plan usage or pu.
- The fallback "no usage readings" is for a CLI that is neither billed nor
  read. It has no window, counts in no other one, records no plan usage, and
  nothing is estimated for it.
- A window is per agent: its own readings, runs, expected usage and limit hold.
- A usage limit that any CLI reports when hit makes its runs wait.
- The budget belongs to the agent's id. A further billed CLI needs no other
  place than those of StR-91: its adapter declares that it is billed and how
  its tokens are priced, and its one settings entry holds its budget. Where
  feature #190 names a budget or a price for Codex only, this feature keys it
  by agent id. A budget that is not set does what #190 does for Codex.
- The cost pane says that pu and the share of the monthly budget are missing
  for a billed CLI. For a CLI with neither limit it says that dollars are
  missing too. It drops no figure that feature #190 shows.
- The contract suite checks each of the three rows.

## Rejected

- No bound for every CLI without readings: it drops the Codex budget.
- A money budget for every CLI without readings: a CLI on a flat plan has no
  price per token.

## Consequences

- Only a CLI that is neither billed nor read can spend without a bound of
  bureau42's until it reports a limit. The step budget and the timeout bound
  each of its runs.
- The pu figures and the share of the monthly budget are incomplete once a
  billed or an unread CLI runs; the dollar figures only for an unread one.
- SYS-166 as written covers every CLI without usage readings. It has to be
  narrowed to one that is also not billed per token.
