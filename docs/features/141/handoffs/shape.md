# Handoff: Shape #141

## State

- Wrote `docs/features/141/feature.md` (vision, assumptions, five demo
  scenarios).
- Rerun: fixed the Check finding that a daemon with no heartbeat ever has no
  "since when". Its line now says `no heartbeat yet`, and the vision, the
  assumptions, SYS-70 and SYS-71 except it from the since-when rule.
- Added StR-1 to `docs/requirements/stakeholder.md` and SYS-70 to SYS-76 to
  `docs/requirements/system.md`. Reused SYS-60 (names) and SYS-67 (database
  connection).
- No code, test or ADR changed. Nothing was run or tested.

## Assumptions

- ASSUMPTION: `b42 stuck` only reports; telling the owner is the script's job.
- ASSUMPTION: a deploy is under way while `deploy_hold` is at most 60 minutes
  old, and excuses only the heartbeat.
- ASSUMPTION: a database with no heartbeat ever is stuck; its line says
  `no heartbeat yet` with no time.
- ASSUMPTION: a limit is reached at exactly that age, by the database's clock.
- ASSUMPTION: every Inbox kind counts, from when the item was raised.
- ASSUMPTION: every step run in state `running` counts, from its start.
- ASSUMPTION: queue entries `queued`, `updating` and `checking` count, from
  their `updated_at`.
- ASSUMPTION: lines name things as SYS-60 does, give the local date and time,
  and are grouped daemon, Inbox, steps, queue, each oldest first.
- ASSUMPTION: the database has 10 seconds to answer; the failure line goes to
  standard output.

## Owner answers

none

## Next

For the owner, at T1:

- The issue wants the owner to know "without looking for it". This feature
  alone does not do that: until a script runs `b42 stuck` and tells the owner,
  nobody is told.
- A new green `main` deletes the open `deploy` item and raises a new one
  (`crates/b42-wire/src/deploy.rs`), so its 10 minutes start again. If `main`
  moves more often than that, a waiting deploy question is never reported.
- A deploy that died or whose rollback failed leaves the hold set
  (`crates/b42/src/deploy.rs`). Hence the 60 minute cap; without it a dead
  daemon could stay unreported.

For Design and Cut:

- The queue writes `updated_at` when it writes an entry's state, not on each
  look at CI (`crates/b42-queue/src/engine.rs`). Its default wait for checks is
  also 30 minutes, so the queue line will mostly show entries that wait.
- Heartbeat, hold and local time zone have readers in `crates/b42-store`
  (`heartbeat.rs`, `hold.rs`). The hold's reader does not return `since`.
- The failure to read the database must not print the password (SYS-67).
- Titles in a line may come from pull requests: keep each to one line, without
  control characters.
