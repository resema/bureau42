# ADR-0008: G2 building blocks

- Status: accepted (owner, 2026-12-23, G2 design Q1, Q4, Q6, Q7 and §2; UI
  design Q1 to Q6)
- Requirements: SYS-16 to SYS-29

## Context

The G2 design and the UI design list smaller choices that need no ADR of
their own. This record keeps them in one place, as ADR-0004 does for G1.

## Decision

| Choice | Source |
| --- | --- |
| A feature enters as an issue labelled `feature`, the same as bugs (ADR-0001) | G2 Q1 |
| Design writes arc42 deltas and ADRs only; spikes wait until a feature needs one | G2 Q4 |
| The demo uses 2 or 3 seeded feature ideas, filed by `b42 demo seed-feature` | G2 Q6 |
| One design pull request per feature on `feature/<issue>`; Shape, Design and Cut each add commits | G2 §2, owner decision 3 |
| The design pull request merges through the queue right after T2; T2 is the merge approval; demo project only | G2 §2, owner decision 3 |
| Shape, Design and Cut are playbooks (`shape.md`, `design.md`, `cut.md`) for the one agent image, with a fresh session per step | G2 §2, owner 2026-12-22 |
| Sonnet at medium effort for all three steps, a token budget each (owner, 2026-12-23: the F7 runs at medium wrote usable documents) | G2 §2, F7 |
| Each feature reserves a block of StR, SYS and ADR numbers in Postgres before its first Shape and Design run; it numbers only inside its block, and gaps are never filled (`ASSUMPTION`: 10 StR, 10 SYS, 5 ADR per block) | F7 run, PR #36 |
| A design pull request that the queue fails with "conflict with main" gets one Rebase step: an agent merges the default branch in, keeps both sides and renumbers nothing; then it queues again. A second conflict raises an exception (`ASSUMPTION`: one automatic rebase per queue failure) | F7 run, PR #37 |
| Feature states: `idea`, `shaped`, `intent-ok`, `designed`, `cut`, `cut-ok`, `planned`, plus `exception` and `dropped` | G2 Q7, slice F1 |
| "Needs you" reaches the owner as a herdr toast; herdr hides it only while its own tab is active | UI Q1 |
| Tabs grow with the goals: G2 adds Board and Runs; Decide stays the `prefix+i` overlay | UI Q2 |
| Runs show on a Runs tab, and a pane closes 10 minutes after its run ends | UI Q3 |
| A `b42 board` ratatui pane is the overview | UI Q4 |
| The daemon stays in a pane; launchd waits until G5 | UI Q5 |
| Screens are reviewed as text mock-ups, then as a `b42 board --demo` prototype, before real data is wired in | UI Q6 |

## Consequences

- G2 is built in the slices U1 and F1 to F7 (G2 design, Q7).
- U1 shows the owner its prototype before it is wired to real data.
- Two features in flight at once no longer collide on numbers, and their
  design pull requests merge without the owner. Rebase handles only the
  documents of a design pull request; conflicts in code between slices go to
  the resolve step of G3. No new state: Rebase runs while the feature is in
  `cut-ok`.
