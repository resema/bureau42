# G3 results: three slices build in parallel (B6, not run yet)

The end-to-end demo of G3, against the Demo bar of
[the G3 design](G3-three-slices-build-in-parallel.md) Q7 A. This file is the
runbook and the empty result tables. Nothing here is measured yet. Fill it in
after the run.

## The Demo bar

`ASSUMPTION`: the numbers are the design's, not measured (Q7 A).

| Item | Bar |
| --- | --- |
| Slices | three, merged |
| At once | at least two slices at once |
| Touches | zero (every Inbox answer from `planned` on counts, a permission prompt too) |
| Time | at most 45 minutes from `planned` to `built` |
| Plan usage | at most 0.6 pu from `planned` to `built` |

A missed bar is never read as met. If a measured result misses an item, say
so in the table and propose changing the bar openly to the owner (what it
becomes and why); the owner decides. Do not rerun until it passes and report
only that run, and do not reword the bar after the fact.

## Before the run

The run needs B3 (slice queueing, Resolve) and B4 (feature workspace) merged
and deployed, and the daemon running the new build. Do not start it before.

1. Check the build and the daemon, in bureau42's own herdr (never the owner's):

   ```sh
   b42 up
   b42 status --line
   ```

2. Check that Test and Build can run without a Claude permission prompt
   (design section 6). Every prompt is a touch.

3. Reset the demo repo and seed idea 4 (payment terms on an invoice). The
   expected plan is three slices: A (due date) and B (early payment amount) in
   parallel, C (printout) after both. `ASSUMPTION`: Cut decides the slices; if
   it cuts another DAG, say so in the log and judge the bar as written (three
   slices, two at once):

   ```sh
   b42 demo reset --repo resema/bureau42-demo --yes
   b42 demo seed-feature 4
   ```

4. Note the issue number that `seed-feature` prints. It is `<n>` below. After
   T1 and T2, check the cut with `b42 plan`.

## During the run

Do not answer anything that is not asked. The first two Inbox items are G2's:
T1 (intent) and T2 (cut) are touches before `planned` and are not counted.
After the design PR merges the feature is `planned`, and from then on no
answer is allowed.

Watch, without touching:

```sh
b42 feature list          # state of the feature: planned, building, built
b42 steps                 # the Test and Build runs per slice
b42 cost                  # plan usage, runs with their cost
b42 inbox                 # must stay empty; anything here is a touch
```

Expect: A and B start in the same scheduler pass, C stays `waiting` until both
are `shipped`, then C runs. Note anything else (an exception, a rerun, a
rebase, a Resolve run, a path rejection) in the log below.

## The report

When the feature is `built` (or when it has stopped):

```sh
b42 feature report <n>
```

It reads Postgres only. It prints, for the feature:

- time and plan usage from `planned` to `built`;
- per slice: Test, Build and Rebase/Resolve runs with their pu and wall time,
  the exceptions raised, and the time from start to shipped;
- the most slices with a run at the same time;
- the touches: answered Inbox items (feature, slices and the permission
  prompts of their runs) from `planned` on, and the open ones;
- PASS or FAIL for each item of the bar.

What the schema cannot show, and how the report stands in for it:

- `planned` has no timestamp. The report takes the merge of the design PR
  (the queue entry) and says so; without it, the first slice start.
- Slices keep no state history. "At once" counts slices with step runs that
  overlap in time. The span from `started_at` to `shipped_at` is shown too, but
  it holds the CI and queue waits, so it is an upper bound only.
- Queue wait per slice (design section 6) is not in the report: the queue
  entry of a slice PR is not linked to the slice yet. Read it from
  `b42 queue` by hand, or leave it to a later change.

Also check on GitHub, as G1 and G2 did: each slice PR merged through the queue
on its CI proof, `main` is green at the end, and the slices' red commits add
only tests.

## Result

Fill in after the run. Copy the numbers from `b42 feature report <n>`.

### Feature (demo issue #)

| Item | Bar | Measured | Result |
| --- | --- | --- | --- |
| Slices merged | 3 | | |
| Slices at once | at least 2 | | |
| Touches | 0 | | |
| Planned to built | at most 45 min | | |
| Plan usage | at most 0.6 pu | | |

### Per slice

| Slice | Test runs | Build runs | Rebase/Resolve | Plan usage | Agent wall | Exceptions |
| --- | --- | --- | --- | --- | --- | --- |
| A | | | | | | |
| B | | | | | | |
| C | | | | | | |

### Log

- Seed to `planned`:
- Touches (what, when, why):
- Reruns, exceptions, path rejections:
- Rebase or Resolve runs:
- Queue wait per slice:

## Found during the run

Fill in.

## Proposal to change the bar

Only if an item missed. Say which item, the measured value, the proposed new
value and why. The owner decides. Until then the item stays "not met".

## Open

- `ASSUMPTION`: the bar's numbers (Q7 A).
- `ASSUMPTION`: Sonnet at medium effort for Test, Build and Resolve (design
  section 2); no high-effort run is planned.
