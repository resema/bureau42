# Handoff: Shape #141

## State

- Rerun with the owner's note of 2026-12-26: besides `b42 stuck`, an observer
  in `b42 supervise` looks every minute, shows lines on the daemon pane and
  raises its own Inbox items.
- The note replaces "one command, no change to the daemon, no migration,
  changes nothing". `b42 stuck` itself still only reads.
- Updated `docs/features/141/feature.md` (vision, assumptions, eleven demo
  scenarios).
- Added StR-2, and SYS-77 to SYS-79. StR-1, SYS-70, SYS-71 and SYS-73 to
  SYS-76 are unchanged. SYS-72 now excepts the observer's own items, as SYS-79
  does.
- Second rerun, after the Check step: fixed that contradiction, and corrected
  the claim that no Inbox answer restarts the daemon or takes an entry out of
  the queue. `drop` and `send back` on a protected pull request and `approve` on
  a `deploy` item do (read in `crates/b42-queue`, `crates/b42-wire` and
  `crates/b42d`).
- Reused SYS-10, SYS-11, SYS-30, SYS-60, SYS-65 and SYS-67.
- No code, test or ADR changed. Nothing was run or tested.

## Assumptions

- ASSUMPTION: a deploy is under way while `deploy_hold` is at most 60 minutes
  old, and excuses only the heartbeat.
- ASSUMPTION: a database with no heartbeat ever is stuck; its line says
  `no heartbeat yet` with no time.
- ASSUMPTION: a limit is reached at exactly that age, by the database's clock.
- ASSUMPTION: every Inbox kind counts except the observer's own; every step run
  `running`; queue entries `queued`, `updating`, `checking` by `updated_at`.
- ASSUMPTION: lines name things as SYS-60 does, grouped daemon, Inbox, steps,
  queue; the database has 10 seconds to answer.
- ASSUMPTION: the observer's sign of life is one line per minute.
- ASSUMPTION: after three crashes `b42 supervise` stays and observes; it ends
  with `b42 down`, a signal or a clean end of `b42d`.
- ASSUMPTION: every item is information with `ok`; none offers a choice.
- ASSUMPTION: a step or queue entry that waits for an open Inbox item raises no
  item.
- ASSUMPTION: after `ok` no new item while the same thing stays stuck; an item
  closed by itself is no owner touch.

## Owner answers

- Owner's note, 2026-12-26: "the observer must be shown on the daemon pane, and
  when something happens it must send a message to the Inbox, as an interaction
  or as information."
- From the same note: the observer runs in `b42 supervise`, outside `b42d`; one
  open item per stuck thing; an unanswered one closes by itself; a waiting
  Inbox item and an unreadable database show on the pane only; it repairs
  nothing; a migration is allowed if a new item kind needs one.

## Next

For the owner, at T1:

- The case that started this, a deploy question that waited, gets a pane line
  only: no new item and so no new toast. That follows "no new item about an
  item". If you want to be told again, say how.
- `b42 down` ends the observer too. A factory that is down on purpose, or by
  mistake, is reported only by `b42 stuck`.
- No item of the observer offers a choice, since it repairs nothing. "Restart
  the daemon" would be a new action, and a hung daemon cannot carry out an
  answer itself. The items of protected pull requests and deploys keep their
  own answers, which act.
- A new green `main` replaces the open `deploy` item
  (`crates/b42-wire/src/deploy.rs`), so its 10 minutes start again.

For Design and Cut:

- `sys65_after_three_crashes_it_stops_and_says_why`
  (`crates/b42/tests/supervise.rs`) waits for `b42 supervise` to exit. With
  SYS-77 it stays, so a story must name that test to change it.
- The tests there run `b42 supervise` with only `B42_HOME` set. Make sure the
  observer cannot reach the live database from a test and write items there.
- After a give-up, `b42 up` alone will see `supervise` running and not restart
  the daemon (`panes::is_daemon`). `b42 down`, `b42 up` still does; the message
  already says so.
- "One item per thing" must survive a restart of `supervise` (every deploy does
  one) and an answered item, so it needs a record in Postgres. That likely
  means a migration, with or without a new kind.
- An `exception` item may have the one option `ok`, but reports count
  exceptions by subject. The observer's items must not count there.
- `b42d`'s feed keeps row 1 of the pane and scrolls the rest
  (`crates/b42d/src/feed.rs`). The observer writes into the same pane.
- A queue entry names its item in `ask_item_id`; a permission item has the
  subject `run <step run id>`.
- The queue's default wait for checks is also 30 minutes, so the queue line
  will mostly show entries that wait.
- `crates/b42-store` reads heartbeat, hold and local time zone; the hold's
  reader does not return `since`.
- No error text may show the database password (SYS-67). Keep titles from pull
  requests to one line, without control characters.
