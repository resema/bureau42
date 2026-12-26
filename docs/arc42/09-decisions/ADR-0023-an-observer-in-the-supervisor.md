# ADR-0023: An observer in the supervisor says what is stuck

- Status: proposed (owner, 2026-12-26: where the observer runs, what it shows
  and that it repairs nothing; the rest is `ASSUMPTION`)
- Requirements: StR-1, StR-2, SYS-70 to SYS-79
- Design: F141 (issue #141)
- Adds to: ADR-0022 decision 2 (what the supervisor does after giving up)

## Context

A deploy question waited 3 h 45 min in the Inbox and nobody was told. The
daemon cannot report that it is itself stuck, so whatever watches must run
outside it. The daemon's pane already runs `b42 supervise`, which outlives a
hung or crashed `b42d`. SYS-12 says live state is written by the daemon only.

## Decision

1. An observer is a task inside `b42 supervise`, not part of `b42d` and not a
   process of its own. It looks once a minute.
2. It and `b42 stuck` use one look: one function that reads Postgres in a read
   only transaction and returns what is stuck.
3. The observer is a second writer of Postgres, and only of its own rows: items
   of the new kind `stuck` and the table `stuck_things`, which remembers which
   stuck thing has had an item. This is the owner's exception to SYS-12.
4. Its items have the one answer `ok`. No code acts on the answer. An item
   still open when its thing clears is closed by the observer.
5. After the third crash of `b42d` the supervisor no longer exits. It starts
   nothing again, goes on observing and ends on a signal with exit code 1
   (`ASSUMPTION`).

## Alternatives

- In `b42d`: cannot report a hung or dead daemon.
- A process of its own (or `launchd`, `cron`): more to install, start, stop and
  deploy, and no place on the daemon pane.
- Items of kind `exception`: reports count exceptions by subject, and `b42
  stuck` would need a join to leave the observer's items out.
- No table, the item's title or subject as the memory: a text that is shown to
  the owner would become a key.

## Consequences

- A migration is needed: the kind `stuck` and the table `stuck_things`.
- `b42 down` ends the observer too. Then only `b42 stuck` reports.
- A supervisor that cannot start `b42d` at all still exits with an error, and
  nothing observes (`ASSUMPTION`: left as it is).
- After a give-up, `b42 up` sees a running supervisor and does not restart the
  daemon; `b42 down` and `b42 up` do, as the pane's message says.
- ADR-0022's list of what a rollback loses grows by the observer's items. A
  thing that is still stuck gets a new one.
- If the observer itself hangs or dies, only its missing line on the pane shows
  it.
