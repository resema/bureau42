# 6. Runtime view

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056).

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

## `b42 up` with an older Plan tab

A pane labelled `plan` in the tab `plan` is the old tree. `b42 up` replaces it
and its `plan-chat` with the three panes, and the old chat session ends. A
`plan` pane elsewhere is left as it is. A tab that the owner closed stays
closed.

## A step run starts on its CLI (F190)

The lane or scheduler routes the step by `[agent]`, as before. The runner then:

1. Stops if a deploy holds new steps (SYS-64).
2. Judges the limit of the step's CLI, before anything is cloned:
   - Claude: reads the plan usage if due, then asks the plan window;
   - Codex: asks the budget. Claude's window, its readability and a hit usage
     limit are not looked at.
3. Takes the run mode: interactive only if `B42_RUN_MODE` says so, the CLI can
   do it and no other decision makes the step headless, else headless
   (ADR-0054, amending ADR-0009; ADR-0056). So `decide` (ADR-0036, on the
   default branch) stays headless on Claude too.
4. In one transaction, under the one admission lock: judges the limit again,
   reads the deploy hold and inserts the run with its `agent`. A Codex run is
   inserted with the expected spend as `cost_usd`, marked estimated.
5. Runs the container. At the end of a Codex run that reported tokens, it
   replaces `cost_usd` with the tokens times the price read in step 4 and
   clears the mark. Otherwise the expected spend stays.

A refusal records nothing and changes no state of the work. The lane treats it
as a wait, logs the reason, and a later pass asks again. A missing price is
such a wait.

## Claude's window is full, Codex has room

```text
pass         lane or scheduler        runner                  Postgres
 | bug fix ------>|-- fix (claude) ------>|-- window full ------->|
 |                |<-- waits -------------|                       |
 | next bug ----->|-- reproduce (codex) ->|-- budget has room --->|
 |                |                       |-- insert, run ------->|
```

The bug sweep goes on to the next bug after a wait. A lane still runs one agent
step at a time, so a running step there delays the next one of either CLI.

## The scheduler starts stories

For each story whose next tick starts a run (`ready`: Test; `building` without
a green commit: Build; `queued` with input: Resolve):

1. Ask the gate for that step. If it gives a reason, take no slot and log the
   reason once per pass and reason.
2. Else count the slots. A `building` story counts for nothing only if it has
   no green commit (`green_sha` empty), no run going on and a Build the gate
   holds. Other `testing` and `building` stories count as before, also one with
   a green commit that waits for CI.
3. With a slot under `story_cap`, start the run.

So more than `story_cap` stories can be begun. No more than `story_cap` story
runs go on at once, both CLIs together, because every run takes a slot
(ADR-0055, amending ADR-0013; ADR-0056).

The gate reads no plan usage itself; it judges by the recorded reading. The
daemon's usage loop keeps that current: every 30 seconds it reads when a
reading is due, whether or not any run starts (ADR-0013, amendment of
2026-12-26). So a Claude story held for an expired reading is judged anew on a
pass after the next successful read.

## The feature lane under a full limit

A Shape run held by either limit undoes the claim and claims nothing more in
this lane run, as under "The lane takes the next feature". A feature already in
`now` that waits for a later step counts against the feature cap.
