# Handoff: fix #159

## State

Fixed. `b42-postgres && cargo nextest run --workspace --profile ci` passes (975
tests, 1 skipped), with the three `bug159` tests. `cargo fmt --check` and clippy
with `-D warnings` pass. No test file is changed or added.

- The Claude adapter reads the limit message only from an `assistant` line of
  the model `<synthetic>`. The runner kills the run with `usage-limit`.
- The lanes get `PlanWindowHeld`: the work item stays, no Inbox item, no rerun
  used up.
- Migration 0043 adds `step_runs.limit_reset_at`. A `usage-limit` row no longer
  refuses the same input (SYS-9) and does not count as the last typed-into run.
- The guard holds until the reset. The reason and time show in the daemon log,
  the cost line and the cost pane. The feed says `waits`, and the story report
  does not count the run as failed.
- Found on the way: the runner decoded lines after redacting the token. With the
  one-letter token of the runner tests no line parsed. It now decodes the raw
  line and redacts the transcript and the typed text.
- SYS-38 in `docs/requirements/system.md` has a paragraph for this.
- A temporary test, run and then deleted, showed: an unreadable time holds
  until a newer reading; the same input then runs again; after a readable reset
  has passed, the step starts and succeeds.
- Unit tests of the message parsing are in
  `crates/b42-agent-claude/src/limit.rs`.

## Assumptions

- ASSUMPTION: the message starts with `You've hit your` and names a limit, or
  starts with `Usage limit reached`. Only the 5 hour form was seen.
- ASSUMPTION: the headless stream and the session file carry the same line form.
- ASSUMPTION: only a clock time with a zone, as `10pm (UTC)`, is read. A time
  with a date (perhaps the weekly form) counts as unreadable.
- ASSUMPTION: a 5 hour reset more than 6 hours ahead has passed already and
  counts as unreadable.
- ASSUMPTION: with an unreadable time the hold ends at the next reading, after
  30 minutes at the latest. Without that bound no reading might ever come.
- ASSUMPTION: the hold applies to every repository and step, as the plan is one.
- ASSUMPTION: the row keeps status `failed` with reason `usage-limit`; no new
  status value.

## Owner answers

none

## Next

- No committed test covers the restart after the reset, an unreadable time or
  the visible reason. A later change could add them in `crates/*/tests/`.
- The run list of the cost pane still draws `usage-limit` like other reasons of
  a run that did not succeed.
- Confirm the weekly message when it is first seen.
- #145 touches the same guard code (`b42-store/src/usage.rs`).
