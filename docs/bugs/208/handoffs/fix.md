# Bug #208: fix handoff

## State

- A `/usage` result with a week line and no "Current session" line is now 0 %
  of the 5-hour window. A session line in an unknown form is still an error.
- That 0 % reading is stored with no reset time, so the cost pane shows no
  made-up "resets" time.
- A run starts only on a reading at most 5 minutes old. The usage is read
  anew from 4 minutes on, by the runner and the daemon. If that read fails,
  the older reading starts no run.
- The cost pane and the scheduler's `plan_window` still use a reading for 30
  minutes (`READING_TTL_MINUTES`).
- SYS-38 and ADR-0013 are amended.

## Assumptions

- ASSUMPTION: right after a reset the `/usage` text is the known form without
  the "Current session" line. It was not captured.
- ASSUMPTION: "a few minutes" is 5 (`START_READING_MINUTES`), and 4 for
  reading anew (`READ_ANEW_MINUTES`). The one minute between them keeps a
  reading from expiring while a run is being prepared.
- ASSUMPTION: the freshness limit applies to reading and starting, not to
  what the cost pane shows.

## Owner answers

none

## Next

- The owner should confirm the 5 minutes. They tighten the owner decision of
  2026-12-24 (30 minutes) for starting runs.
- `claude -p "/usage"` now runs about every 4 minutes instead of every 30. It
  starts no model turn.
- Capture the real output at the next window reset and put it in the parse
  test. If it differs from the assumed form (for example, a session line
  without a reset time), this fix does not cover it.
- The 30-minute gap also let 18 runs start on one reading. Within 5 minutes
  several runs can still start on the same reading; only the expected usage of
  runs in flight holds them back.
