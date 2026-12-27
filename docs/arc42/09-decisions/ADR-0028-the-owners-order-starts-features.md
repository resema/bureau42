# ADR-0028: The owner's order decides which feature starts

- Status: proposed (feature #149). The intent is approved; every line marked
  `ASSUMPTION` is not confirmed by the owner
- Requirements: SYS-82 to SYS-86

## Context

The feature lane ticks every feature with design work, in the order of
recording, with no limit (`b42-wire/src/features.rs`). A new idea therefore
starts at once. The owner now releases ideas and orders them. "Not started"
cannot be read from the state: a send-back at T1 returns a started feature to
`idea` (SYS-20).

## Decision

1. The feature states of ADR-0008 stay. The plan is two nullable columns of
   `features`: `next_rank` (the place in the owner's order) and `started_at`
   (`ASSUMPTION`: names).
2. The column of the roadmap is derived from them and the state, in one
   function, the first rule that applies:

   | Column | Rule |
   | --- | --- |
   | not shown | state `dropped` |
   | `done` | state `accepted` |
   | `now` | `started_at` set, or state not `idea` |
   | `next` | `next_rank` set |
   | `later` | all others |

3. There is one order across repositories and milestones. Releasing takes the
   next value of a sequence, so it goes last; earlier and later swap the ranks
   of two neighbours of `next`; parking clears the rank (`ASSUMPTION`).
4. The feature lane ticks an `idea` only when it has started. After the
   started features, while the repository has fewer features in `now` than
   `feature_cap` (`bureau42.toml` on the default branch, default 2,
   `ASSUMPTION`), it claims the first of its features in `next`, then ticks
   it.
5. A claim is one conditional update that sets `started_at`. Park, release and
   reorder are conditional on it being unset, so the daemon and the owner
   cannot both win. If the tick fails and the feature has no Shape run (held
   plan window, error before the run), the claim is undone and the rank is
   still there (`ASSUMPTION`).
6. The migration sets `started_at` for every feature that has left `idea`, has
   a pull request or has a Shape run. All others get no rank, so they are in
   `later` (`ASSUMPTION`).

This replaces "Shape starts when a feature is recorded" (SYS-17). Intake and
the states do not change.

## Not chosen

- New states `parked` and `released`: every reader of the state (lane, panes,
  monitor, milestone pass) would have to learn them, and a send-back would
  need to know which of them it returns to.
- The order as GitHub labels or a file in git: it is live state (SYS-12).

## Consequences

- Good: bureau42 starts nothing the owner has not released, and one query says
  why a feature has not started.
- Bad: features that wait for the owner or are stuck hold their place, so two
  of them stop `next`.
- Bad: a started feature cannot be parked.
- The story cap (SYS-37) applies besides. Bugs are outside the order and the
  cap.
