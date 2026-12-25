# ADR-0017: The Accept step

- Status: accepted (owner, 2026-12-25: G4 design Q1, Q2 and Q3 as
  recommended)
- Requirements: SYS-47, SYS-48, SYS-49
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
| An acceptance test that is red on its own scenario opens one `bug` issue per failing test, marked `<!-- b42:acceptance feature=<n> test=<path>::<name> -->`, none while an open one has the marker; the bug lane fixes it and Accept runs again; a second red round is an Inbox exception | G4 Q2 A |
| The bug lane proves the bug with a failing test of its own on the default branch: the issue holds the scenarios and the test output, and the acceptance test stays on the unmerged `accept/<n>` | B3 |
| The lane waits in `fixing` until every bug of the round is `done` in `bugs`; the state, the issue numbers and the round count are in `accepts`, so a daemon restart changes nothing (migration 0033) | B3 |
| A dropped bug raises an Inbox exception once the other bugs of the round have ended | Owner decision 2026-12-25 |
| `retry` of any Accept exception counts red rounds and queue failures afresh | Owner decision 2026-12-25 |
| Every JUnit test name is its own failing test, so each parametrized case gets its own issue | Owner decision 2026-12-25 |
| A red `main` at the merge commit of the acceptance pull request on an acceptance test is a bug, opened by the monitor (ADR-0019); the lane waits and accepts once the head of `main` is green. `retry` of an exception raised before this takes the same path | Owner decision 2026-12-25 |
| `ASSUMPTION`: a red `main` there with no red acceptance test stays an Inbox exception (the monitor opens no bug for it); `retry` reads CI at the merge commit again | B5 |
| A bug issue of this lane that is closed before the bug lane took it in counts as dropped | B5 |
| A failed or cancelled queue entry of the acceptance pull request is queued again once by itself; the second failure is an Inbox exception, and `retry` counts afresh (no Resolve step for Accept) | Owner decision 2026-12-25 |
| A green CI run is accepted only with evidence: the `junit` artifact of a successful run of the pushed commit shows at least one test under `tests/acceptance/<n>/` that ran and passed, one in every `test_*.py` or `*_test.py` file the step wrote, and none there that failed. A skipped test did not run. A missing or unreadable report is a rejected result (one rerun, then an exception) | Owner decision 2026-12-25 |
| Which scenario a test covers is not checked: nothing records it in a form the daemon can read | B2 |
| Keeping the slice tests out of the agent's input is a playbook rule | Owner decision 2026-12-25 |
| The step uses the runner's default model and budget, with no Accept cap; a cap is set after the first real runs are measured | Owner decision 2026-12-25 |
| A feature with no `## Acceptance demo` raises an Inbox exception | Owner decision 2026-12-25 |
| Scenarios must be runnable as plain tests | Owner decision 2026-12-25 |

## Consequences

- Good: an independent check of each feature; the test files remain for the
  monitor (B5).
- Bad: the target repository's CI must upload its JUnit report as the
  `junit` artifact, also on success; else every Accept is rejected.
- Bad: the clone holds the slice tests, so the playbook asks the agent not to
  read them; this is an instruction, not a mount rule.
- Good: a red scenario is fixed with no owner touch.
- Bad: the second Accept run writes new tests, which need not be the ones that
  were red.
