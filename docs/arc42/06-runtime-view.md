# 6. Runtime view

This file so far holds only the scenarios of F141 (ADR-0023).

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
