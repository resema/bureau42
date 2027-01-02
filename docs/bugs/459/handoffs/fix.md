# Handoff: fix #459

## State

- The measurement is NOT done. This step had no access to the live
  `step_runs` rows or transcripts: only `B42_TEST_DATABASE_URL` is set, and
  there is no runs directory in this sandbox. There is no table, and the
  issue was not updated.
- So it is still unknown why the 11 runs timed out. No limit, number of
  parallel runs or story was changed.
- Done, the "Shift left" part, in `crates/b42-wire/src/agent.rs`: the detail
  of a timeout now says whether the run had committed, how many other runs
  overlapped it and for how many seconds at least one did. Example:
  `the step ran longer than 1200 s; it had not committed; other runs beside
  it: 3, for 900 s of its time in total`.
- "Committed" means at least one commit since the base. It does not mean the
  step had finished its work or written its handoff.
- `cargo nextest run` for `b42-wire`, `b42d` and `b42-acceptance`: 292 passed
  (after `cargo build -p b42`), including the three `bug459` tests.
  `clippy -D warnings` and `fmt --check` pass for `b42-wire`.
- Cargo ran with `CARGO_HOME=/tmp/cargo-home`; the default was not writable.

## Assumptions

- ASSUMPTION: "beside others" means another `step_runs` row whose time
  overlaps the run's, in any repository.
- ASSUMPTION: a row without an end counts only while its status is `running`.
- ASSUMPTION: the report change is worth shipping without the measurement,
  since it does not depend on its result.
- ASSUMPTION: the grace of #455 is not in this checkout, so nothing here
  builds on it or changes it.

## Owner answers

Inbox item 737, answered by "Claude on the owner's behalf":

- This step runs the measurement, read-only, over the timed-out runs of the
  last 7 days; the table goes into the handoff and the issue. (Not possible
  here, see State.)
- Then the smallest fix the table supports. A longer limit per step kind is
  fine; fewer runs at once or a split of a story goes to the owner first.

Inbox item 739:

```text
Question:
The measurement of inbox item 737 could not run in this step (no live data). Will you have it run where the live database and runs directory can be read, before any limit changes?

Answer:
Claude on the owner's behalf: done, the table is on #459 (comment of 2027-01-02). 28 timeouts in 7 days; for 21 of them the same story's step succeeds in under 600 s, and they ran beside a median of 5 other runs. So no limit change now: keep 1200 s. Finish this step with the timeout detail you built (committed or not, runs beside) and leave #459 open, as you said. We look again after the next 10 timeouts, with that detail.
```

## Next

- Merging this does not resolve #459: the cause of the timeouts is open. Do
  not close the issue on this change.
- To measure, run this read-only query on the live database. It was tried
  only on an empty stand-in table. `ok_s` is the mean length of successful
  runs of the same step and story.

```sql
select t.id, t.step, t.feature_id, t.bug_id, t.story_id,
  round(t.wall_s) as s,
  (select round(avg(k.wall_s)) from step_runs k
    where k.status = 'succeeded' and k.step = t.step
      and k.feature_id is not distinct from t.feature_id
      and k.bug_id is not distinct from t.bug_id
      and k.story_id is not distinct from t.story_id) as ok_s,
  (select count(*) from step_runs o where o.id <> t.id
      and o.started_at < t.ended_at
      and o.ended_at > t.started_at) as beside
from step_runs t
where t.exit_reason = 'timeout'
  and t.started_at > now() - interval '7 days'
order by t.id;
```

- Whether a past run had committed is not in `step_runs`. Look at each run's
  clone, `<runs dir>/<id>/work` (`git log`), and `transcript.jsonl` beside it.
  The default runs dir is `~/.local/share/bureau42/runs`.
- QUESTION: The measurement of inbox item 737 could not run in this step (no
  live data). Will you have it run where the live database and runs directory
  can be read, before any limit changes?
