# ADR-0019: The monitor and the Plan tab changes

- Status: accepted (owner, 2026-12-25: G4 design Q7 to Q10 as recommended);
  the lines marked `ASSUMPTION` are not decided
- Requirements: SYS-53, SYS-54, SYS-55
- Design: [G4: a goal is reached and closes itself](../../design/G4-a-goal-is-reached-and-closes-itself.md)

Names: see [ADR-0020](ADR-0020-names-levels-and-ids.md)
(slice is now story, product goal is now milestone).

## Context

A feature that is `accepted` can be broken later by a merge or by drift (a
dependency, the clock). The demo project has no running product to probe.

## Decision

| Choice | Source |
| --- | --- |
| The monitor watches the default branch only: CI of its head after a merge, and the acceptance tests of accepted features once a day. No probes of a running app, no agent | G4 Q7 A |
| A red acceptance test opens one `bug` issue per test, none while an open one has the same marker; the bug lane fixes it, and the milestone stays open meanwhile | G4 Q8 A |
| The Plan tab shows a tree (milestone, feature, story), no feature DAG (`ASSUMPTION`: features of a milestone are independent) | G4 Q9 A |
| Regrouping in the Plan tab is by keyboard | G4 Q10 A |

## As built (G4 B5)

- `b42_feature::monitor`, run every 60 s by `b42d`, per registered repository,
  under an advisory lock. State: tables `monitor` and `monitor_bugs`
  (migration 0034).
- "After every merge" is read from the head of the default branch, so merges by
  hand count too. `ASSUMPTION`: only the head is read; merges between two
  passes, or during a downtime, are judged once.
- The daily run asks GitHub to re-run the workflow runs the head already has on
  the default branch. It needs no change in the target repository, no agent and
  no plan usage. A downtime gives one run, not one per missed day.
  `b42 monitor --now` makes it due at once (the demo's hand trigger).
  Checked on 2026-12-25 on bureau42's own CI: a re-run succeeds, and its
  report artifact replaces the first one under the same name.
- `ASSUMPTION`: GitHub refuses to re-run a run older than 30 days. A head with
  no merge for that long gets no daily run; the status line says why. The way
  out, not built: `workflow_dispatch:` under `on:` in the target's CI workflow,
  and a dispatch when the re-run is refused.
- A red test is matched by `tests/acceptance/<n>/` to a feature that is
  `accepted` or `built` (owner, 2026-12-25: a red `main` right after the Accept
  merge is a bug once the monitor exists). The Accept lane then raises nothing
  and accepts the feature once the head is green (ADR-0017).
- The marker is `<!-- b42:acceptance feature=<issue> test=<path>::<name> -->`,
  the same for Accept and the monitor, instead of the `monitor:<feature>:<test>`
  line of the design's section 2.
- The bug lane's red proof (SYS-3) accepts, for a bug with this marker, a red
  run of the acceptance tests that the unfinished bugs of the repository mark:
  they are red on `main` already. The fix still has to turn every test green.
- Owner decision 2026-12-25: a red head with no red acceptance test (another
  test, a broken build, no readable report) opens no bug and no Inbox item. The
  status line says it: the daemon logs each change of it and `b42 monitor`
  prints it. The milestone is open anyway while `main` is red (SYS-52).
- `ASSUMPTION`: a flaky red is not run a second time before the bug is opened;
  the marker limits it to one open issue per test.

## Consequences

- Good: no LLM and no plan usage; the cost is CI minutes.
- Good: one signal per cause; the issue is the record the bug lane reads.
- Bad: two acceptance tests broken by one cause give two bugs. One fix turns
  both green, and the second bug then cannot be reproduced: it ends in an
  exception.
- Bad: a `built` feature alone gets no daily run; if its monitor bug is closed
  without a fix, it waits for the next merge.
- Bad: a repository's open bugs are read 100 at a time; a monitor bug past the
  first page would count as closed.
- Bad: for a project that deploys, this is a regression watch on `main`, not
  production monitoring (Q7 B is the extension).
