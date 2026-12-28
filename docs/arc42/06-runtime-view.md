# 6. Runtime view

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F199 (ADR-0058, ADR-0059).

## `b42 stuck`

1. Connect, read in one read only transaction, close. The whole of it has 10
   seconds (`ASSUMPTION`).
2. Print one line per stuck thing and exit 1, or print `nothing is stuck` and
   exit 0.
3. On any failure to read, print `cannot read the database: <why>` to standard
   output and exit 1.

It runs no migration and reads only tables that exist without this feature.

## One pass of the observer

The first pass is one minute after `b42 supervise` starts, then one a minute.

1. Connect anew and take one look, as `b42 stuck` does.
2. For each row of `stuck_things` whose `key` and `since` are not in the look:
   close its item if still open, and delete the row. While a deploy excuses the
   daemon, leave the `daemon` row and its item as they are (`ASSUMPTION`: an
   excused daemon has not cleared).
3. For each stuck daemon, step or queue entry that waits for no open item and
   has no row: insert the item and the row in one transaction. Then show the
   toast (SYS-11).
4. On the pane: a line for each thing that is stuck now and was not at the last
   pass, a line for each that has cleared, then the sign of life with the time
   and the number of stuck things.

The pane's comparison is kept in memory, so a new supervisor shows all that is
stuck. Which things have had an item is kept in Postgres, so it raises no
second one.

If the look fails, the pane says that the database cannot be read. Nothing is
written, nothing is called cleared, and the last comparison is kept.

## The daemon hangs, then goes on

```text
b42d            Postgres                 observer                 owner
 | beat            |                        |                       |
 x (frozen)        |                        |                       |
 |                 |<-- look (age >= 2 min) |                       |
 |                 |<-- item + row ---------|-- pane line, toast -->|
 | goes on: beat ->|                        |                       |
 |                 |<-- look (fresh) -------|                       |
 |                 |<-- close, delete row --|-- "cleared" --------->|
```

## The daemon keeps crashing

At the third crash in 10 minutes the supervisor says why, starts nothing again
and waits for a signal. The observer goes on, finds the heartbeat 2 minutes
old and raises the daemon's item. On the signal the supervisor exits with 1.

## The lane takes the next feature

One lane run per repository, under its advisory lock, as before.

1. Tick every feature that has work or waits for an answer, without the
   `idea`s that have not started.
2. While fewer features of the repository are in `now` than `feature_cap`:
   claim the first of `next` (ADR-0030) and tick it.
3. If that tick fails and the feature has no Shape run (the plan window holds
   the run, or an error before it, as when GitHub is down), undo the claim and
   claim nothing more in this run. The next lane run tries the same feature
   again.
4. Stop when `next` has none for this repository.

If `bureau42.toml` cannot be read or is invalid, nothing is claimed and the
log says why. A Shape run holds up the rest of the lane, so the next claim
waits for it, and the features behind it can still be reordered or parked.

## Release and reorder

```text
owner        pane or b42            Postgres               lane
 | p (release)    |-- rank = next value -->|                  |
 | K (earlier)    |-- swap two ranks ----->|                  |
 |                |                        |<-- claim first --|
 | p (park)       |-- if not started ----->|                  |
 |<-- "F25 has started" (no row changed) --|                  |
```

The writes of one reorder are one transaction, serialised by an advisory
lock, so two writers cannot give two features one place.

## The requirements pass

Run by `b42d` every 30 seconds, per repository (`ASSUMPTION`).

1. Read the head of the default branch. If it moved, read `system.md` and
   `stakeholder.md` there and replace the repository's rows.
2. For each feature with a design pull request that is not merged, do the same
   at the pull request's head, into the feature's rows.
3. Take what a feature fulfils from the same source: the StR of the `Serves:`
   line of its `feature.md`, the SYS of its `Reuses:` line, and the SYS in its
   reserved block that the file has. Its stories' `builds` are in Postgres.
4. Once a design pull request is merged, delete the feature's branch rows.
   Its `feature.md` is read from the default branch once, and its links are
   kept (`ASSUMPTION`).

A failed read keeps the rows as they are and stores no new head, so the next
pass tries again. A feature that was merged before F149 is read on the first
pass.

## One key in the Plan tab

1. A pane maps the key and calls the shared handler.
2. A planning key calls the same function as its command. A refusal is shown
   in that pane and nothing changes.
3. A selection, `tab` or `enter` writes `plan_view`.
4. Both panes look at `plan_view` every 250 ms and reload when it changed,
   and reload everything every 2 seconds as today (`ASSUMPTION`).

`n` and `i` ask for their text in the pane where the key was pressed. While
it asks, that pane takes every key.

## A deploy with its rehearsal

The journal goes `building`, `rehearsing`, `waiting`, then as in ADR-0022.
Before `building` ends nothing is new. A rehearsal left by an earlier run is
removed before anything else (SYS-136).

| Step | What happens |
| --- | --- |
| `database` | folder; new container, random password; wait for TCP |
| `dump` | `pg_dump` of live in the live container, into `live.dump` |
| `restore` | into a database with the live database's name |
| `empty` | truncate every table but `_sqlx_migrations` |
| `start old` | `current` at the old build; `b42 up`; its heartbeat |
| `stop old` | the old build's `b42 down`; the daemon lock is free |
| `start new` | switch; `b42 up` migrates; the new build's heartbeat |
| `stop new` | the old build's `b42 down`, as a rollback does |
| `start old again` | switch; restore and empty if migrated; heartbeat |
| `remove` | stop herdr; remove container, folder and dump |

```text
deploy        live instance        rehearsal instance      container
  | build           | runs              |                      |
  |-- run container ------------------------------------------>|
  |-- pg_dump ----->|                   |                      |
  |-- restore, empty ----------------------------------------->|
  |-- up, down, up, down, up ---------->|--- heartbeats ------>|
  |-- remove --------------------------->x                     x
  | hold, wait, back up, try, switch (SYS-64)
```

Each step writes one line to the deploy log. Each heartbeat has the deploy's 2
minutes. All steps together have 10 minutes, of which the last is kept for
`remove` (`ASSUMPTION`).

## A rehearsal fails

1. The step ends with an error, or its command is killed at the deadline.
2. The last lines of the rehearsal's `daemon.log` and herdr `server.log` go
   into the deploy log.
3. `remove` runs. It has its own time even when the deadline has passed.
4. The deploy gives up: `failed`, no hold was set, the live daemon never
   stopped.
5. The Inbox exception names the step and the reason, then the command
   `<B42_HOME>/releases/<running sha>/b42 install <new sha>` and that it skips
   the rehearsal, then the last log lines. `B42_HOME=…` precedes the command
   when the home is not the default.

A failed `remove` also fails the rehearsal (`ASSUMPTION`). The folder stays, so
the next deploy or install tries again, and the item names what is left.

## A deploy dies during the rehearsal

The journal says `rehearsing`. The next run stops the rehearsal's herdr,
removes its container and folder, gives the old deploy up and starts afresh.
Until then the second instance keeps running; it can do nothing.

## `b42 install <sha>`

1. Lock, check that the release is there, remove a rehearsal left over.
2. End an unfinished deploy (ADR-0059).
3. Set the hold. Write the journal. Stop the daemon and its herdr.
4. Dump, restore into `<db>_try`, drop it. On failure start the old release,
   lift the hold, end as `failed`.
5. Record the dump in the journal, then switch `current`.
6. `b42 up`, await the heartbeat for 2 minutes. With it: lift the hold, `done`.
7. Without it: roll back as a deploy does, raise the exception, exit 1.

## `b42 up` with an older Plan tab

A pane labelled `plan` in the tab `plan` is the old tree. `b42 up` replaces it
and its `plan-chat` with the three panes, and the old chat session ends. A
`plan` pane elsewhere is left as it is. A tab that the owner closed stays
closed.
