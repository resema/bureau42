# Handoff: story `stay-after-giveup` of F141, Test step

## State

- Tests are in `crates/b42/tests/supervise.rs`. No stubs.
- Changed: `sys65_after_three_crashes_it_stops_and_says_why`. It runs three
  `b42 supervise` at once, one each for SIGTERM, SIGINT and SIGHUP. It waits
  for the give-up message, waits 17 s more, then asserts: still running, three
  starts, the message with `exit status: 3`, three errors in `daemon.log`,
  and exit code 1 after the signal. It takes about 22 s.
- The test helper `supervise` now sets `B42_DATABASE_URL` to a closed port and
  `B42_DB_KEYCHAIN_ITEM` to `bureau42-test-absent`, for all three tests.
- `cargo nextest run --workspace --profile ci --no-fail-fast`: 944 pass, 1 is
  skipped, 1 fails: the changed test, because `b42 supervise` has already ended
  with code 1 when it should still be running.
- "Every other ending stays" is covered by the two unchanged tests
  `sys65_a_crash_is_restarted_and_a_clean_end_is_not` and
  `sys65_a_signal_reaches_the_daemon_and_nothing_starts_again`.
- The acceptance demo scenario "a daemon that keeps crashing" also needs the
  observer (later stories), so it has no test here.

## Assumptions

- ASSUMPTION: "keeps running" is checked for 17 s after the give-up, which is
  longer than a third pause would be (16 s).
- ASSUMPTION: the give-up message keeps the words `crashed 3 times` and
  `exit status: 3`, as the spec says "it says why as now".

## Owner answers

- Owner's note on the rejected attempt: "The cause is fixed on main: the
  failing test sys68_the_lane_numbers_on_from_this_repositorys_documents was
  wrong (#146). Your tests were not the problem. Try again."

## Next

- Change only the give-up branch in `crates/b42/src/supervise.rs`: after
  `say(...)`, wait for `stop.asked()` and then return `Ok(1)`.
- A signal during a pause between starts still returns 0.
- The module comment and the message can stay; the message's advice
  (`b42 down` and `b42 up`) is not asserted.
