# Reproduce #202: a waiting queue entry is reported as stuck

## State

- Added two failing tests to `crates/b42/tests/stuck.rs`. No other code
  changed.
- `sys74_bug202_an_entry_behind_another_is_not_stuck_on_its_own`: the front
  entry is `updating` for 5 hours, a second one is `queued` behind it. Only
  the front one may be reported. Today both are.
- `sys74_bug202_a_slow_ci_run_is_not_stuck`: the real queue engine
  (`run_repo`) with `b42_queue::fake::FakeForge` whose checks stay `Pending`.
  Both entries are aged to 31 minutes. Neither may be reported. Today both
  are.
- After `b42-postgres`, `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1127 tests, 1125 passed, these 2 failed, 1 skipped.
  `cargo fmt --all` then reformatted one statement of the new test.
- The daemon runs the queue with `RunOpts::default()`
  (`crates/b42d/src/main.rs:233`), whose check timeout is 30 minutes. By the
  code (`crates/b42-queue/src/engine.rs:443-458`) an entry whose checks stay
  pending that long is failed with `timed out waiting for checks`. A CI run
  of 50 minutes, as in the issue, would hit this. It was not run or tested
  here, and it is a separate matter from the stuck-check.

## Assumptions

- ASSUMPTION: "behind another entry" means a `queued` entry of the same
  repository while an earlier one is `updating` or `checking`. An entry that
  waits for the owner does not block the ones after it, as the engine skips
  it.
- ASSUMPTION: the slow-CI test expects no report at all at 31 minutes, as
  "How to show it" says. A fix that reports the front entry with "waits for
  CI run `<id>`" (also allowed by expectation 2) would fail it.
- ASSUMPTION: the fix learns of the running CI from the database or from a
  longer limit. `b42::stuck::look` takes only a connection, so the test
  cannot hand it a forge. A fix that asks the forge from the stuck-check
  needs the test to pass the fake in.
- ASSUMPTION: the right limit for a CI run is not known. The test only asks
  that it is more than 31 minutes, or that the run is known to be running.

## Owner answers

none

## Next

- Fix the queue part of `look` (`crates/b42/src/stuck.rs:186-198`).
- Some older tests in `crates/b42/tests/stuck.rs` expect several stale
  entries of one repository to be reported each. By reading them, the fix
  will have to change at least
  `sys74_a_queue_entry_is_stuck_after_30_minutes_without_a_change`,
  `sys74_a_queue_entry_is_named_as_its_bug_feature_or_story` and
  `sys70_daemon_items_steps_and_entries_each_oldest_first`.
- SYS-74 (`docs/requirements/system.md:732-737`) says every pull request in
  the queue for 30 minutes without a change is reported. Expectations 1 and 2
  differ from that text, so it needs an update with the fix.
- Expectation 3 is covered here only for an `updating` that never ends. "No
  CI run" and "a run that ended without the queue noticing" have no new test.
