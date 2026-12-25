# ADR-0017: The Accept step

- Status: accepted (owner, 2026-12-25: G4 design Q1 and Q3 as
  recommended); the red path (Q2) is added by G4 B3
- Requirements: SYS-47, SYS-48 (SYS-49 with B3)
- Design: [G4: a goal is reached and closes itself](../../design/G4-a-goal-is-reached-and-closes-itself.md)

## Context

`built` proves that CI is green after the last slice. The last slice's
tests came from the acceptance scenarios, so a second check only adds value
if it is independent of the slices that made the code.

## Decision

| Choice | Source |
| --- | --- |
| A new runner step `accept` (playbook `playbooks/accept.md`) writes acceptance tests from the feature's `## Acceptance demo` and the public interface; its context pack holds the demo and the test command, not the slice tests or diffs | G4 Q1 A |
| The step may write only under `tests/acceptance/<n>/` (plus its handoff); the daemon rejects anything else or a `never:` path, reruns once, then raises an Inbox exception; an identical rerun is refused by the runner (SYS-9) | G4 section 2 |
| The tests go through branch `accept/<n>` and a pull request into the bug lane's merge queue on their CI proof, as slices (ADR-0013) | G4 section 2 |
| The lane's state is a row in `accepts` (migration 0028), not a feature state: `built` goes to `accepted` or `dropped`, never to `exception` | G4 Q3 A, B1 |
| When the pull request is merged and CI on the default branch is green at the merge commit, the feature becomes `accepted` | G4 Q1 A, Q3 A |
| `ASSUMPTION`: until B3, an acceptance test that is red on its own scenario raises an Inbox exception (`retry` runs the step again, `drop` leaves the feature `built`); a red `main` after the merge and a failed queue entry do too (no Resolve step for Accept) | B2 |
| `ASSUMPTION`: a green CI run that ran no scenario is not detected; only a red run that names no test, or tests outside the folder, is a rejected result | B2 |

## Consequences

- Good: an independent check of each feature; the test files remain for the
  monitor (B5).
- Bad: the clone holds the slice tests, so the playbook asks the agent not to
  read them; this is an instruction, not a mount rule.
- Open: the red path (SYS-49) is B3's.
