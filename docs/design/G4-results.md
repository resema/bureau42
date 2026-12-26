# G4 results: a milestone is reached and closes itself (B8, 2026-12-26)

The live run of G4 against the demo bar of
[the G4 design](G4-a-goal-is-reached-and-closes-itself.md) section 4. G4's demo
bar is **met**: seven items by `b42 milestone report`, the eighth (regroup) by
hand. It is one run, on the demo project.

Names follow
[ADR-0020](../arc42/09-decisions/ADR-0020-names-levels-and-ids.md): a goal is a
milestone, a slice a story. Times are UTC; pu is the plan usage unit of the
earlier results.

## What to know before reading the table

- **The Accept cost bar was raised before the run**, from 0.15 to 0.20 pu per
  feature (owner, 2026-12-25), because the one real Accept run until then used
  0.149 pu. Both runs here are also under the old 0.15 pu.
- **Touches count from each feature's `built` on** (owner, 2026-12-25). Three
  Inbox answers came before that and are not counted: two intents and one cut.
- **The break was pushed to the demo's `main`, not merged through the queue**
  (owner, 2026-12-25): the queue refuses a red CI. The bar says "within 15
  minutes of its merge"; the time here counts from the push.
- **The bug lane was changed for this case before the run** (PR #123): its red
  proof tolerates tests that are already red on `main`. The break made five
  tests red, one acceptance test and four story test cases.
- **The regroup was done in the real Plan pane (`b42 plan`) in a
  pseudo-terminal**, with the pane's keys sent by a script, not by a person in
  a herdr tab.

## Result

Milestone M1 "Demo: VAT and discounts are clear", on `resema/bureau42-demo`:
F60 "Work out the VAT inside a gross price" and F61 "Show the percentage on a
percent discount line". bureau42 ran at `208b824`.

| Item | Bar | Measured | Result |
| --- | --- | --- | --- |
| Features | two, from `built` to `accepted` | 2 of 2 | met |
| Touches | 0 | 0 answered, 0 open | met |
| Accept cost | at most 0.20 pu per feature | F60 0.136 pu, F61 0.131 pu | met |
| Accept time | at most 20 min per feature | F60 3.5 min, F61 3.0 min | met |
| Milestone close | within 2 min of the last accept | 0.5 min | met |
| Monitor | break found within 15 min, one bug, no duplicate | 1.1 min, 1 bug, 0 duplicates | met |
| Reopen | open while the bug is open, closed after the fix, no touch | reopened 0.9 min after the break, closed 0.5 min after the fix | met |
| Regroup | one feature moved in the Plan tab, one row changed, no pull request, no commit | see [Regroup](#regroup) | met, by hand |

`b42 milestone report M1` itself ends with "not shown (1 not measured)": Postgres
keeps no history of moves, so it never judges the last item.

## Log

| Time | What |
| --- | --- |
| 25 Dec 21:17 | Milestone seeded on the reset demo |
| 25 Dec 21:40 | Last Check run of the evening; the intents wait for the owner |
| 26 Dec 07:02 | Both intents approved |
| 07:07:36 | Cut of F60 approved (it adds an ADR); the cut of F61 passed on its own |
| 07:09:31 | Plan of F61 merged |
| 07:10:03 | Plan of F60 conflicts with `main`; a Rebase run solves it |
| 07:11:52 | Plan of F60 merged |
| 07:14:50 | F61 `built` |
| 07:17:20 | F60 `built` |
| 07:17:50 | F61 `accepted` |
| 07:20:50 | F60 `accepted` |
| 07:21:19 | M1 closes |
| 07:21:59 | Daily run started by hand (`b42 monitor --now`); green |
| 07:24:02 | The break is on `main` (`5cc26a2`) |
| 07:24:53 | M1 opens again |
| 07:25:10 | Bug #68 opened, for the red acceptance test of F61 |
| 07:29:23 | Fix merged through the queue (demo pull request #69) |
| 07:30:24 | M1 closes again, 6.4 min after the break |

The fix removed the eleven lines the break had added and nothing else in
`src/`. It added one regression test and changed no existing test.

## Plan usage

No bar, measured for later goals. All 21 step runs succeeded.

| Part | pu |
| --- | --- |
| F60, Shape to Accept | 1.441 |
| F61, Shape to Accept | 1.183 |
| Bug #68, Reproduce and Fix | 0.361 |
| Whole run | 2.984 |

The parts are sums of rounded values and differ from the whole by 0.001.

## Regroup

An empty milestone M2 was made in the pane (`n`), then F61 was moved to it
(`m`, `j`, `enter`). Before and after the move:

- of the two features only F61 changed, in `milestone_id` and `updated_at`;
- the demo had 50 pull requests and its `main` was at `e02c582`, both times;
- bureau42's `main` was at `208b824`, both times.

F61 was then moved back the same way, so that the report on M1 still shows the
whole run. M2 stays, empty and open.

## What the run did not show

- An Accept that finds a real defect: both features passed at the first try, so
  the red path of Accept (SYS-49) did not run.
- Two bugs from one cause, or two unrelated breaks at once. The known gaps there
  stay open.
- A person using the Plan tab in herdr.
- A repository other than the demo. Merging without the owner stays limited to
  it.

## Observation

One long planning step holds back the other features: F60 waited 2.2 minutes
after its cut was approved, while F61 went through Cut and Check.
