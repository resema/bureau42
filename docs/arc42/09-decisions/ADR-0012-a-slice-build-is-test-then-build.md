# ADR-0012: A slice build is a Test step, then a Build step

- Status: accepted (owner, 2026-12-24: G3 design Q1 as recommended, A)
- Requirements: SYS-35, SYS-68
- Amended: G5 design Q3 A (2026-12-26): the Test step may add empty stubs

## Context

G3 builds the slices that Cut planned. Each slice has a `spec` with scenarios.
The bug lane (ADR-0002) already proves a fix with a red test and a green test,
and CI, not an agent, is the judge. A slice needs the same proof, or an agent
could weaken its own test to make the build pass.

## Decision

A slice is built by two agent steps and CI:

1. **Test** writes the slice's scenarios as tests only, from the slice's
   `spec` and the feature's acceptance scenarios (SYS-18). CI must fail on
   exactly those tests (the red proof).
2. **Build** writes the code and may not touch those tests. CI must pass (the
   green proof).

Where the repository's `bureau42.toml` allows it (`stubs`, SYS-68), Test may
also add empty stubs outside the test paths, so that a test of new code compiles
and fails by name; Build replaces them. `ASSUMPTION`: the G5 design takes Q3 A
for the owner to veto.

"Verify" is CI, not an agent. Both steps are playbooks (`test.md`,
`build.md`) for the one agent image, a fresh session each. Test and Build use
Sonnet at medium effort with a token budget and a wall timeout each
(`ASSUMPTION`: no high-effort run measured; as G1 and G2).

## Options considered

| Option | Means |
| --- | --- |
| **A. Test, then Build (decided)** | Test-first, two steps, as the bug lane |
| B. One Build step | One run, cheaper; nothing stops the agent from weakening its own test |
| C. Build, then an agent Verify | Costs a run and judges in prose what CI can show |

## Consequences

- Good: the proof is CI on tests the Build step could not change.
- Bad: two runs per slice instead of one. `ASSUMPTION`: about 0.07 pu (Test)
  plus 0.09 pu (Build) per slice, from the G2 results.
- Open: Check does not run on slices in G3 (`ASSUMPTION`: CI is the proof;
  measure first).
