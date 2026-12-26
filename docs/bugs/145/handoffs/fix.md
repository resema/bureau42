# Fix #145: the guard reads the actual plan usage

## State

- The estimate is gone from the guard, the cost pane and the cost line. With no
  current reading, `b42_runner::plan_usage::refresh` runs
  `claude -p "/usage" --output-format json` (no terminal, stdin closed) and
  records the figures. A failed read starts no run, is shown with its reason,
  and is retried after a minute at the earliest.
- The read happens before a run and in a new daemon loop (every 30 s, only when
  a reading is due).
- New migration `0039`: column `plan_usage_readings.read_error`. It is under a
  protected path, so the owner is asked at merge.
- SYS-38 and ADR-0013 are amended.
- `bug145` passes. `cargo clippy --workspace --all-targets -- -D warnings` is
  clean.
- **The full test command is not green.** Test files were not changed. The real
  `claude` was never called: a fake came first on `PATH`.
  - With a fake that fails, as where no `claude` is installed: 945 tests, 43
    failed.
  - With a fake that reports 0 %: 933 passed, 12 failed, 1 skipped.
- The 12 assert the removed behaviour (estimate, or the headless addition):
  - `b42::cli`: `sys45_b42_cost_line_demo_prints_the_runs_tab_line`
  - `b42-board::cost`: `sys45_the_cost_line_has_today_...`,
    `real_usage_the_cost_line_and_pane_use_a_valid_reading_...`
  - `b42-feature::sched`: `sys38_held_window_starts_nothing_...`,
    `sys38_a_window_that_closes_during_a_pass_...`
  - `b42-runner::runner`: `sys38_a_window_at_85_percent_starts_nothing`,
    `sys38_a_run_in_flight_holds_back_one_...`
  - `b42-store::usage`: `sys38_window_sums_runs_...`,
    `sys38_runs_in_flight_and_the_new_one_...`,
    `sys38_tasks_at_the_same_time_...`,
    `real_usage_a_reading_after_its_reset_...`,
    `sys38_a_headless_run_that_ended_after_the_reading_...`
- The other 31 (`b42-runner`, `b42-wire::agent`) start a run with no reading in
  the database, so they now ask `claude`. They need a seeded reading or a fake.
  Where the real `claude` is on `PATH`, as in the step image, they would call
  it.
- Unit tests inside `src/` that built an estimate were rewritten (`usage.rs`,
  `cost.rs`, `cost_render.rs`); the one for the estimate's `ASSUMPTION` note
  was replaced by one for the pane without a reading.
- `Source::Estimate` is left as a deprecated alias of `Source::Unread`, only so
  that the existing test files compile.
- A second fix step on 2026-12-26 re-ran both cases on the committed code and
  got the same counts: 902 passed and 43 failed with a failing fake, 933 and 12
  with a 0 % fake. `cargo fmt --all --check` and clippy are clean. It changed
  only this handoff.
- A third fix step, started with "The fix step produced no commit" as the CI
  output, found the fix already committed (`e6dfb36`) and `bug145` passing.
  It re-ran both cases: 902 passed and 43 failed with a failing fake, 933 and
  12 with a 0 % fake. Format check and clippy are clean. It also changed only
  this handoff.

## Assumptions

- ASSUMPTION: a `Current session` line without `resets ...` cannot be read. If
  Claude Code prints that for an unused window (0 %), no run would start until
  some other session opens a window. Only the form in the issue was checked.
- ASSUMPTION: a reset time already past counts as a failed read.
- ASSUMPTION: a read that takes over 30 s has failed.
- ASSUMPTION: the week line is optional; only the session line is required.
- ASSUMPTION: the guard's addition for headless runs was an estimate of spent
  usage and goes with the decision. The usage expected of runs in flight stays
  (owner, 2026-12-25).
- ASSUMPTION: the daemon may read as soon as a reading expires, also with no
  run waiting, so that the cost pane has a figure.
- ASSUMPTION: the plan window is the Claude account's, so the daemon reads it
  with the Claude adapter, whatever agent the steps use.

## Owner answers

- The owner's decision of 2026-12-26, from the issue: "read the actual usage,
  do not estimate."

## Next

- **Another fix step under the same rule cannot turn CI green.** 12 tests
  require what the owner's decision removes. Someone must be allowed to edit
  test files; a fake `claude` in CI alone would still leave those 12 red.
- The tests above need a follow-up that may edit test files: rewrite the 12 and
  give the other tests a fake `claude` or a seeded reading. Then remove the
  `Source::Estimate` alias. Until then CI is red.
- Check what `/usage` prints right after a window reset (first `ASSUMPTION`).
- A headless run's usage is now seen only with the next reading, up to 30
  minutes later. If that is too blind, a run's end could expire the reading.
- `docs/design/look-test.md` still speaks of an estimate in the plan window
  note.
