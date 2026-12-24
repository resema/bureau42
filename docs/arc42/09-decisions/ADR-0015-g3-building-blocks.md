# ADR-0015: G3 building blocks

- Status: accepted (owner, 2026-12-24: G3 design Q5 to Q8 and §2 as
  recommended; no choice in §2 vetoed)
- Requirements: SYS-35 to SYS-43

## Context

The G3 design lists smaller choices that need no ADR of their own. This
record keeps them in one place, as ADR-0004 and ADR-0008 do for G1 and G2.

## Decision

| Choice | Source |
| --- | --- |
| A feature is `built` when every slice is `shipped` and CI on `main` is green, with no owner touch and no T3. The last slice's scenarios are the acceptance demo, so green `main` proves it. Deploy and the Accept step are G4 | G3 Q5 A |
| Feature states `building` and `built` are added: `planned`, `building`, `built` | G3 Q5, §4 |
| A herdr workspace per building feature: left `b42 feature <n>`, centre the feature's run panes (closed 10 minutes after each run ends), right the slice's spec. Opened when the feature turns `building`, closed 10 minutes after `built` | G3 Q6 A |
| Demo bar: three slices, at least two at once, merged with zero touches, at most 45 minutes and 0.6 pu from `planned` to `built` (`ASSUMPTION`: 45 minutes and 0.6 pu, from the G2 results and the first measured Check). If the measured cost misses, the bar is changed openly | G3 Q7 A |
| Slice plan B1 to B6: B1 states, scheduler and usage guard; B2 Test and Build steps; B3 slice queueing, Rebase, Resolve (after B1, B2); B4 feature workspace and `b42 feature` (after B1); B5 demo seed; B6 end to end (after all) | G3 Q8 |
| Slice states: `waiting`, `ready`, `testing`, `building`, `queued`, `shipped`, plus `exception`, `dropped` | G3 §2 |
| Test, Build and Resolve use Sonnet at medium effort, a token budget and a wall timeout each (`ASSUMPTION`: no high-effort run measured) | G3 §2 |
| A rerun needs new input (failure text); identical reruns are refused | G3 §2, principle 7, SYS-9 |
| A slice PR merges through the queue on its CI proof, no owner approval, demo project only | G3 §2, ADR-0002, decision 3 |
| Check does not run on slices in G3 (`ASSUMPTION`: CI is the proof; measure first) | G3 §2 |
| Live state (slice runs, queue entries, guard usage) is in Postgres only | decision 2 |

## Consequences

- Good: a seeded feature reaches `built` with no touch when nothing fails.
- Bad: `ASSUMPTION`: cap 3, 45 minutes, 0.6 pu and Sonnet at medium are not
  measured on slices yet; the end-to-end slice (B6) measures them.
- Open: each Claude permission prompt in a Test or Build run is a touch
  (ADR-0009, ADR-0010); permissions must be settled before the demo.
