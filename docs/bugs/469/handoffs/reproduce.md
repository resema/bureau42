# Reproduce handoff: #469

## State

- Added `crates/b42-runner/tests/bug469.rs` with two tests. Both fail on the
  current code: the run is still going 10 s into a 500 ms step limit.
  - `bug469_a_container_start_that_never_answers_ends_at_the_limit`
  - `bug469_a_container_check_that_never_answers_ends_at_the_limit`
- Run with `cargo nextest run -p b42-runner --profile ci`: 132 tests, 130
  passed, the 2 new ones failed, 1 skipped.
- The cause in the code, in `crates/b42-runner/src/runner.rs`:
  - The step limit's clock starts only after `start_in` returns, so a start
    that hangs is never limited.
  - In the interactive loop the limit is checked only between polls.
    `is_running` is awaited outside that check, so a hang there stops it.
- These show two ways a run can outlast its limit. They do not show which one,
  if either, held runs 978, 979 and 980. No daemon log or run data was here.
- Not covered: a fast "no network" reason. The bug accepts the step limit
  instead, so the tests accept any failure reason or an error.
- The other awaits on the container (`kill`, `stop`, `wait`, `remove`) have no
  time limit either, and have no test here.
- No bug code was changed.

## Assumptions

- ASSUMPTION: a `docker` call that stopped answering is a possible cause of the
  stuck runs. It was not observed.
- ASSUMPTION: another possible cause is that the Mac slept. The limit uses
  tokio's monotonic clock, which I believe does not advance while macOS sleeps.
  I did not verify this, and no test here covers it.
- ASSUMPTION: "ends within its limit" covers the container start too, so the
  start counts against the step limit.
- ASSUMPTION: fake container runtimes stand in for the "container without a
  route out" of the bug. No real container or network cut was run.
- ASSUMPTION: 10 s for a 500 ms limit counts as "far past" it.

## Owner answers

Inbox item 756:

```text
Question:
Was the Mac asleep between 09:10 and 11:15 on 2027-01-02? If so, the fix also needs a wall-clock limit, and a test for it.

Answer:
Claude on the owner's behalf: yes. pmset -g log: 'Entering Sleep state due to Clamshell Sleep' at 09:20:24 CET (on battery), only DarkWakes of a few seconds every ~15 min after that, lid opened 12:30:14. Runs 978-980 started 09:10-09:20, so they slept with the Mac. So add a wall-clock limit (time that also counts while asleep, e.g. SystemTime, not Instant) with its test, and bound every await on the container as you propose, removing an abandoned container by name.
```

## Next

- QUESTION: Was the Mac asleep between 09:10 and 11:15 on 2027-01-02? If so,
  the fix also needs a wall-clock limit, and a test for it.
- The fix should bound every await on the container by the step limit, not only
  `start_in` and `is_running`.
- If a start is abandoned at the limit, its container may still come up; the
  fix should remove it by name.
- The default Cargo cache was not writable in this environment; the tests ran
  with `CARGO_HOME=/tmp/cargo-home`.
