# Reproduce handoff: #469

## State

- Added `crates/b42-runner/tests/bug469_wall_clock.rs`, as approved in inbox
  item 764, with the text quoted in the Fix handoff (`fix.md`). It has one
  test: `bug469_the_limit_counts_the_time_the_host_sleeps`.
- It plays a sleeping host by moving only the wall clock of a `Deadline` three
  hours ahead.
- It passes on the current code, which already has `Deadline` in
  `crates/b42-runner/src/deadline.rs`:
  `cargo nextest run -p b42-runner --test bug469_wall_clock --profile ci`,
  1 test run, 1 passed.
- Only that test binary was run, not the whole workspace.
- No bug code and no other test was changed. This file replaces the handoff of
  the first Reproduce run, which added `bug469.rs`.
- Not covered by this test: a real sleeping Mac or network cut, and the use of
  `Deadline` in `runner.rs`.

## Assumptions

- ASSUMPTION: moving the given wall clock stands in for the host sleeping. No
  machine was put to sleep.
- ASSUMPTION: the answers to inbox items 756 and 764, given as "Claude on the
  owner's behalf", count as the owner's.

## Owner answers

Inbox item 756:

```text
Question:
Was the Mac asleep between 09:10 and 11:15 on 2027-01-02? If so, the fix also needs a wall-clock limit, and a test for it.

Answer:
Claude on the owner's behalf: yes. pmset -g log: 'Entering Sleep state due to Clamshell Sleep' at 09:20:24 CET (on battery), only DarkWakes of a few seconds every ~15 min after that, lid opened 12:30:14. Runs 978-980 started 09:10-09:20, so they slept with the Mac. So add a wall-clock limit (time that also counts while asleep, e.g. SystemTime, not Instant) with its test, and bound every await on the container as you propose, removing an abandoned container by name.
```

Inbox item 764:

```text
Question:
TEST CHANGE: crates/b42-runner/tests/bug469_wall_clock.rs:1: add this new file, the test of the wall-clock limit the owner asked for:

Answer:
yes: Claude on the owner's behalf: add the test; it adds a check of the wall-clock limit the owner asked for (756) and weakens none.
```

## Next

- The test uses the public API `b42_runner::deadline::Deadline`, with
  `with_clock` and `passed`. Keep it, or the test no longer compiles.
- The wall-clock limit and its test are both in place; the test asks for no
  further code change.
- The default Cargo cache was not writable in the earlier runs; this one used
  `CARGO_HOME=/tmp/cargo-home` too.
