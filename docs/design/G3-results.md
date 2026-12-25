# G3 results: three slices build in parallel (B6 and B7, 2026-12-25)

The end-to-end demo of G3, against the Demo bar of
[the G3 design](G3-three-slices-build-in-parallel.md) Q7 A. This file is the
runbook and the result tables of the B6 and B7 live runs of 2026-12-25. G3's
Demo bar is **met** by the [B7 rerun](#b7-rerun-demo-bar-met). The two earlier
runs did not meet it: two of six items missed in B6, and the first B7 run was
ended before `built`. See [Result](#result) (B6) and
[B7](#b7-the-rerun-with-a-new-demo-feature).

## The Demo bar

The numbers were the design's, not measured (Q7 A, `ASSUMPTION`). The owner
decided on 2026-12-25 after B6: the plan usage bar is at most 1.0 pu for three
slices (was 0.6 pu). "At least two slices at once" stays and was to be shown
by B7; the first B7 run did not show it, the B7 rerun did. Seed to built is a
measured line with no bar until a second number exists; the first B7 run gave
none, as it did not reach `built`, and the rerun gave one (1.724 pu).

| Item | Bar |
| --- | --- |
| Slices | three, merged |
| At once | at least two slices at once |
| Touches | zero (every Inbox answer from `planned` to `built` counts, a permission prompt too; one given after `built` does not) (Owner, 2026-12-25.) |
| Time | at most 45 minutes from `planned` to `built` |
| Plan usage | at most 1.0 pu for three slices, from `planned` to `built` (changed 2026-12-25 by the owner after B6; was 0.6 pu) |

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
  prompts of their runs) from `planned` to `built`, and the open ones; those
  after `built` are listed on their own and not counted;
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

Run: demo issue #45 (resema/bureau42-demo), "Payment terms on an invoice",
feature id 10 in Postgres. Started 2026-12-25 00:00:31 CET (`b42 demo reset`,
then `b42 demo seed-feature 4`). Numbers are from
`b42 feature report 45` and checked against the `step_runs` rows.

Time zone: the report and Postgres print UTC (`show timezone` is `Etc/UTC`).
CET is UTC+1 on that date, so the report's 23:11 / 23:26 on 24 Dec are
00:11 / 00:26 CET on 25 Dec. Times below are UTC unless marked CET.

### Feature (demo issue #45)

| Item | Bar | Measured | Result |
| --- | --- | --- | --- |
| Slices merged | 3 | 3 of 3 shipped | met |
| Slices at once | at least 2 | 1 | **NOT met** |
| Touches | 0 | 0 answered since `planned`, 0 open | met |
| Planned to built | at most 45 min | 15.0 min (23:11:35 to 23:26:32) | met |
| Plan usage | at most 0.6 pu | 1.058 pu | **NOT met** |

Demo bar: NOT met. Two items missed and are not read as met. See
[Proposal to change the bar](#proposal-to-change-the-bar).

`planned` is the merge of the design PR (queue entry), as the report says.

### Per slice

| Slice | Test runs | Build runs | Rebase/Resolve | Plan usage | Agent wall | Exceptions |
| --- | --- | --- | --- | --- | --- | --- |
| A `terms` | 2 (0.268 pu) | 1 (0.171 pu) | 0 | 0.439 | 2.9 min | 0 |
| B `invoice-dates` | 1 (0.161 pu) | 1 (0.169 pu) | 0 | 0.330 | 2.0 min | 0 |
| C `render-terms` | 1 (0.156 pu) | 1 (0.133 pu) | 0 | 0.289 | 1.9 min | 0 |

Here the slice names differ from the runbook: Cut named them `terms`,
`invoice-dates` and `render-terms`, and cut a chain, not the expected DAG (see
Found 1). A, B, C above are the slices in cut order, not the design's A, B, C.

Where the 1.058 pu went, per step (runs 92 to 98):

| Step | Runs | pu | Share |
| --- | --- | --- | --- |
| Test | 4 (92, 93, 95, 97) | 0.585 | 55 % |
| Build | 3 (94, 96, 98) | 0.473 | 45 % |
| Rebase/Resolve | 0 | 0 | 0 % |

One run costs 0.129 to 0.171 pu (mean 0.151). The bar of 0.6 pu is four such
runs. Three slices need six (Test and Build each), so six clean runs cost
about 0.91 pu. The rerun of `terms` Test (run 93, 0.139 pu) is the only
avoidable part (Found 2): without it the feature costs 0.919 pu, still over.

Feature-lane steps before `planned` (not in the bar):

| Step | Runs | pu |
| --- | --- | --- |
| shape | 1 (84) | 0.091 |
| check | 3 (85, 88, 91) | 0.355 |
| design | 2 (86, 89) | 0.197 |
| cut | 2 (87, 90) | 0.212 |
| Total | 8 | 0.855 |

From seed (23:00:31) to built (23:26:32) the feature cost 1.913 pu in 26.0 min.
The feature lane cost 45 % of it, and that part has no bar.

### Log

All times UTC (CET is one hour later).

- Seed to `planned`: seed 23:00:31. shape 23:02:03. T1 (Inbox 27, intent)
  opened 23:03:57, answered 23:04:49 (00:04 CET). Then check, design, cut,
  check, design, cut, check (runs 85 to 91, 23:03 to 23:11). `planned` at
  23:11:35 (design PR merged).
- Touches (what, when, why): none counted, none after `planned`. Before
  `planned` the owner answered T1 (Inbox 27). T2 (cut) was not answered: the
  daemon passed it on its own, so it left no Inbox row (see Open).
  No hand edits, no deploys during the run.
- Reruns, exceptions, path rejections: no exceptions, no path rejections.
  One Test rerun: slice `terms`, run 92 then run 93 (Found 2). The feature
  lane re-ran design and cut once each and check three times (runs 85 to 91).
- Rebase or Resolve runs: none.
- Queue wait per slice: not read. The report does not show it (see "What the
  schema cannot show"). Time from first run start to the next slice's first
  Test start: `terms` 23:12:09 to 23:18:03, then 23:22:03 for the last slice,
  about 5 to 6 min between slice starts, of which the agent runs take about 2
  min.

Timeline of the slice runs (UTC):

| Run | Slice | Step | Start | End | pu |
| --- | --- | --- | --- | --- | --- |
| 92 | terms | test | 23:12:09 | 23:13:11 | 0.129 |
| 93 | terms | test | 23:14:07 | 23:15:05 | 0.139 |
| 94 | terms | build | 23:15:36 | 23:16:30 | 0.171 |
| 95 | invoice-dates | test | 23:18:03 | 23:19:11 | 0.161 |
| 96 | invoice-dates | build | 23:19:36 | 23:20:29 | 0.169 |
| 97 | render-terms | test | 23:22:03 | 23:23:05 | 0.156 |
| 98 | render-terms | build | 23:23:36 | 23:24:26 | 0.133 |

No two runs overlap. Not checked on GitHub in this change: the slice PRs'
queue merges, `main` green at the end, and red commits adding only tests.

## Found during the run

1. **No two slices at once: the cut was a chain, not the scheduler.** Cut
   (run 90) wrote three slices with `after` set in `slices`:

   | Slice | after |
   | --- | --- |
   | `terms` | none |
   | `invoice-dates` | `terms` |
   | `render-terms` | `invoice-dates` |

   Each slice waited for the one before it, so only one could run at a time.
   Cut's own handoff gives the reason: "They are sequential because ...", and
   the assumption "Splitting `terms` and `invoice-dates` further, or running
   them in parallel, gives no gain: both edit `model.py` and the work is
   small." The paths confirm it: `terms` and `invoice-dates` both own
   `src/invoice/model.py`. The bar "at least two at once" could not be met by
   this feature. The slices ran one after another as the queue rules require;
   the report shows "1 slice with a run at once", which is correct. Nothing
   here says the scheduler failed to start a runnable slice.
   The runbook's expected DAG (A and B in parallel, C after both) is an
   `ASSUMPTION` that Cut did not follow. The "at once" path of the scheduler
   was therefore not exercised by B6.
2. **`terms` ran Test twice because the red CI proof was rejected.** Both runs
   have status `succeeded` and no `exit_reason`. Run 92 wrote
   `tests/test_payment_terms.py` with `from invoice.model import PaymentTerms`
   at module level. pytest hit a collection error ("collected 18 items / 1
   error"), the failing test ids did not list the new tests, and CI's red
   proof said "CI fails on tests the Test commit did not add:
   ::tests.test_payment_terms". Run 93 got that text as
   `context/20-previous-attempt.txt` (input hash differs: `19d0b98dee65` vs
   `f6db38e05db6`), moved the import into a `make` helper and into each test,
   and its 17 new tests then failed one by one while the 18 old ones passed.
   Cost: 0.139 pu and about 1 min of wall time. The Test prompt does not say
   that a red test must fail at run time and not at import time.
3. **Both `terms` Test runs committed on `main` of the clone, not on
   `slice/45/terms`.** Run 92 says "The clone had no `slice/45/terms` branch,
   so I created that branch at the same commit"; run 93 says "The working
   directory was on `main` ... I didn't switch branches". The slice still
   shipped, so the daemon copes. Whether it should is open.
   A Test run's clone is on the default branch; the slice branch exists only as
   the push target (`HEAD:refs/heads/slice/<n>/<id>`, forced). The local
   branch name is cosmetic and demo main is never written. Since PR #100, the Test
   footer tells the agent not to create or switch branches.
4. **The reason of a rejected Test run is only visible in the next run's
   context file.** Run 92 is `succeeded` in `step_runs` with an empty
   `exit_reason`. The report counts it as a second Test run but cannot say why.
5. **Feature lane repeats.** Check ran three times, design and cut twice
   (0.855 pu before `planned`). Not counted in the bar, but it is 45 % of the
   whole feature's plan usage. Why check sent the design back was not
   examined here.
6. **The bar of 0.6 pu is below what the step shape allows.** Six runs at the
   measured 0.13 to 0.17 pu each cost 0.8 to 1.0 pu. See the proposal.
7. **The "Demo bar" line of the report says "NOT met"** and the command printed
   it without a prompt. That worked as designed.

## Proposal to change the bar

Two items missed. The owner decides. Until then both stay "not met", and this
run is not rerun until it passes.

The values below were my proposal. The owner decided on 2026-12-25 (see Decided).

| Item | Bar | Measured | Proposed | Why |
| --- | --- | --- | --- | --- |
| At once | at least 2 slices | 1 | keep the bar, change the demo feature | The bar tests the scheduler. A chain cannot test it. Cut was right to chain slices that share `model.py`. |
| Plan usage | at most 0.6 pu | 1.058 pu | at most 1.0 pu for three slices, planned to built | One run costs 0.13 to 0.17 pu (mean 0.151, n 7). Three slices need six. |

Details:

1. At once: do not lower the number. Add a demo feature whose slices touch
   different files and have no `after`, so Cut has no reason to chain them.
   For example: slice 1 a due-date helper in its own module, slice 2 an
   early-payment amount helper in its own module, slice 3 the printout after
   both. Then rerun B6 as a new run (B7) with the same bar. Report B6 as it is:
   not met. Optional second path, if the owner prefers to keep feature #45: a
   scheduler test with a fixed two-slice DAG, outside the Cut step. Both are
   `ASSUMPTION` until the owner decides.
2. Plan usage: base the new value on the measurement. Six clean runs at the
   mean cost 0.91 pu. A bar of 1.0 pu leaves room for one rerun but not two,
   and would have been met only without the `terms` rerun (0.919 pu) and
   missed with it (1.058 pu). If the owner wants a tighter bar, the design
   needs a cheaper Test or Build step (for example lower effort or a smaller
   context), not a number. The effort setting is already `ASSUMPTION` (Open).
3. Per-slice form: the bar could be stated per slice, "at most 0.35 pu per
   slice, Test and Build together" (slices measured 0.289 to 0.439, mean
   0.353). That scales with the number of slices. `ASSUMPTION`.
4. Touches, time, slices merged: keep (all met).
5. Count the feature lane separately. Today `planned` to `built` leaves out
   0.855 pu. Either keep that rule and say so, or add a second line
   "seed to built" (1.913 pu measured). The owner decides.

## B7: the rerun with a new demo feature

Run: demo issue #50 (resema/bureau42-demo), "Export an invoice as CSV, count its
items on the printout, reject impossible VAT rates". Three independent slices
and an acceptance slice after them. `planned` at 2026-12-25 08:52:08 UTC
(design PR merged). The `items-count` slice stopped with an exception at
09:01:08 (Inbox item #31). The owner answered `drop` at 09:07:35 and ended B7
as not met. Numbers are from `b42 feature report 50`, run while the feature was
`building`, and from the `step_runs` rows 110 to 117. Times are UTC.

| Item | Bar | Measured | Result |
| --- | --- | --- | --- |
| Slices merged | 3 | `vat-check` and `csv-export` shipped, `items-count` exception, acceptance waiting | **NOT met** |
| Feature reached `built` | built | no (state `building`) | **NOT met** |
| Slices at once | at least 2 | max 1 run at once | **NOT met** |
| Touches | 0 | 1 needed (Inbox #31; report: 0 answered, 1 open) | **NOT met** |
| Planned to built | at most 45 min | not built (report printed 15.4 min when run) | **NOT met** |
| Plan usage | at most 1.0 pu | 0.826 pu when stopped, not built | **NOT met** |

Demo bar: NOT met.

The run stopped about 9 min after `planned`. The report's own lines say "at most
0.6 pu": `crates/b42/src/report.rs:22` still has
`pub const BAR_PU: f64 = 0.6;`, but the owner's bar is 1.0 pu. Code and this
document disagree.

| Slice | State | Test runs | Build runs | Plan usage | Agent wall | Exceptions |
| --- | --- | --- | --- | --- | --- | --- |
| `csv-export` | shipped | 2 (0.228 pu) | 1 (0.097 pu) | 0.325 | 2.6 min | 0 |
| `items-count` | exception | 1 (0.098 pu) | 2 (0.195 pu) | 0.294 | 2.5 min | 1 |
| `vat-check` | shipped | 1 (0.117 pu) | 1 (0.091 pu) | 0.208 | 1.7 min | 0 |
| acceptance | waiting | 0 | 0 | 0 | 0 | 0 |

No Rebase or Resolve runs. Why `csv-export` ran Test twice was not examined.

### Why only one run at once: the scheduler

The report shows 3 slices in flight at most, but 1 with a run at once. The
runs 110 to 117 do not overlap. `crates/b42-feature/src/sched.rs` `feature()`
awaits one slice after the other, so runs are sequential by construction.
Lines 243 to 251, for slices in flight:

```rust
for s in slices.iter().filter(|s| {
    matches!(
        s.state.as_str(),
        "testing" | "building" | "green" | "queued" | "exception"
    )
}) {
    self.drive(id, &s.id).await;
}
```

Lines 269 to 281, for ready slices (the `started_at` update left out):

```rust
for s in ready {
    if self.active(repo.id).await? >= pass.cap {
        break;
    }
    // ...
    self.drive(id, &s.id).await;
}
```

`drive` (line 300) ticks one slice "until it stops advancing". `run_repo` also
awaits the features one by one (lines 176 to 177).

### Why `items-count` stopped: an existing test had to change

CI was red after Build: `test_render_empty` and `test_render_with_discount` in
`tests/test_render.py` compare the whole printout, which now has the `Items:`
line. The slice spec said: "Existing render tests that compare the whole output
are adjusted to the new line." No step could do that:

- `playbooks/test.md:9`, the Test step: "no change to an existing test".
- `crates/b42-bug/src/policy.rs:248-261`, `check_fix`: a Build commit that
  touches a file in `repro_files` or under the test paths is rejected ("The fix
  must not change test files, it changed: ..."). The slice calls it with its
  `test_files` (`crates/b42-feature/src/slice.rs:1086`).

Both handoffs said so. Test (run 111): "this step may not change existing tests,
so they are left as they are. They will fail after the build until adjusted."
Build (run 117): "The reviewer or Test step must adjust `test_render_empty` and
`test_render_with_discount` ... CI stays red until then."

### `b42 demo reset` does not clear the exception

Read from the code, not tried. `clear_live_state`
(`crates/b42/src/demo.rs:83`) deletes Inbox items by `repo_id` or through
`bugs.inbox_item_id`. Slice and feature exceptions have no `repo_id` (item #31
has none); they hang off `slices.inbox_item_id` and
`features.inbox_item_id`, which the reset does not look at.

## B7 rerun: Demo bar met

Run: demo issue #54 (resema/bureau42-demo), feature idea 5, "Export an invoice
as CSV, count its items on the printout, reject impossible VAT rates", on a
fresh demo (`b42 demo reset` at about 12:30 UTC 2026-12-25; the demo baseline
a0c7121 now also runs CI on `accept/**`). Seeded at 12:31:49. The first run on
claude-sonnet-5-6 and Claude Code 2.1.358; usage parsing worked. Times are UTC.

One touch before `planned`: the owner approved the intent (Inbox #32). The
orchestrator answered it on the owner's explicit word, because the owner was
remote. It is before `planned`, so the bar does not count it.

`planned` was 12:49:25 (design PR merged) and `built` 12:56:52.

### The report at `built`

`b42 feature report 54`, printed at `built`:

```text
PASS  three slices shipped  (3 of 3 shipped)
PASS  feature reached built  (state built)
PASS  at least two slices at once  (3 slice(s) with a run at once)
PASS  zero touches  (0 answered, 0 open)
PASS  at most 45 minutes planned to built  (7.5 min)
PASS  at most 1.0 pu planned to built  (0.894 pu)

Demo bar: met.
```

### Slices and runs

| Slice | State | Test runs | Build runs | Plan usage | Agent wall | Exceptions |
| --- | --- | --- | --- | --- | --- | --- |
| `csv-export` | shipped | 1 (0.175 pu) | 1 (0.189 pu) | 0.365 | 2.1 min | 0 |
| `item-count` | shipped | 1 (0.113 pu) | 1 (0.125 pu) | 0.238 | 1.7 min | 0 |
| `vat-range` | shipped | 1 (0.142 pu) | 1 (0.148 pu) | 0.291 | 1.9 min | 0 |

No Rebase or Resolve runs. A slice run cost 0.113 to 0.189 pu (runs 123 to 128).
Cut named `tests/test_render.py::test_render_empty` and
`::test_render_with_discount` in `item-count`'s `changes_tests` (#109), the two
tests that stopped the first B7 run.

Seed to built cost 1.724 pu (B6: 1.913 pu): 0.830 pu before `planned` and
0.894 pu after.

| Step before `planned` | Run | pu |
| --- | --- | --- |
| shape | 118 | 0.242 |
| check | 119 | 0.113 |
| design | 120 | 0.174 |
| cut | 121 | 0.147 |
| check | 122 | 0.154 |

### The same report after Accept says NOT met

Accept (run 129, 0.149 pu, 64 s) opened and merged demo PR #59 from
`accept/54` at 12:58:56. After that the same command printed NOT met:

```text
FAIL  feature reached built  (state accepted)
FAIL  at most 45 minutes planned to built  (10.2 min)
FAIL  at most 1.0 pu planned to built  (1.043 pu)
```

Cause: `crates/b42/src/report.rs:161` treats a feature as built only while
`state == "built"` and takes the time from `updated_at`; there is no
`built_at` column. Code and the bar disagree.

Owner decision (2026-12-25): B7 counts as met at `built`. The report is fixed
in its own PR: store `built_at`, measure to it, and show the Accept usage on its
own line.

## Open

- Decided (owner, 2026-12-25), replacing the ASSUMPTION of Q7 A for these items:
  plan usage at most 1.0 pu for three slices, planned to built (B6 measured
  1.058 pu, not met against the old and the new bar; B6 stays reported as it
  is); "at least two slices at once" stays and B7 shows it: a live run with a
  new demo feature whose slices touch different files; seed to built is
  reported as a measured line (1.913 pu in B6) with no bar until B7 gives a
  second number. The per-slice form (item 3) was not chosen (owner,
  2026-12-25); the bar is per feature.
- `ASSUMPTION`: Sonnet at medium effort for Test, Build and Resolve (design
  section 2); no high-effort run is planned.
- Decided (owner, 2026-12-25): B7 ends as not met. The Test step may change
  existing tests that the slice plan names. Build still may not touch tests.
- Follow-ups of the first B7 run: the scheduler drives slices in parallel up to
  `slice_cap`; `BAR_PU` in `report.rs` goes to 1.0; `b42 demo reset` clears
  slice and feature Inbox items; B7 is run again on a fresh demo. All four are
  done since (see [B7 rerun](#b7-rerun-demo-bar-met)).
- Decided (owner, 2026-12-25): G3's Demo bar is met by the B7 rerun, counted at
  `built`.
- Follow-up, in its own PR: the report stores `built_at`, measures to it, and
  shows the Accept usage on its own line.
- Seed to built now has a second number (1.724 pu; B6 1.913 pu). Whether it
  gets a bar is not decided.
- Closed (2026-12-25), not a bug and not an owner decision: T2 auto-passed by
  design. Issue #45 carries the daemon comment "T2 passed on its own: no ADR,
  no `never` path, no open Check finding." after Check run 91.
  `crates/b42-feature/src/cut.rs` `t2()` and `t2_reasons()` raise an Inbox
  item only for an ADR file, a slice glob over a `never:` path, Check not run,
  or open Check findings; G2-a design lines 12 and 96 (decision 5, settled)
  say the same. Check ran 3 times (runs 85, 88, 91), the one revise round of
  ADR-0011 / SYS-31.
- Why `terms` Test's commit landed on `main` and not on `slice/45/terms`
  (Found 3).
- Why check sent design and cut back twice (Found 5).
- Queue wait per slice, and the GitHub checks (slice PRs merged through the
  queue, `main` green, red commits add only tests), were not read.
