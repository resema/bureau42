# 6. Runtime view

This file so far holds only the scenarios of F141 (ADR-0023), F149
(ADR-0029, ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209
(ADR-0065).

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

## A step run behind its proxy

```text
runner                 Docker                proxy              Inbox
 | list: built-in + adapter + owner            |                  |
 | network create --internal -->|              |                  |
 | run proxy, join both ------->|------------->| ready            |
 | run step on the network ---->|              |                  |
 |                              |-- CONNECT -->| listed: tunnel   |
 |                              |-- CONNECT -->| refused: line    |
 | read the proxy's lines ---------------------|                  |
 |-- item, unless one is open for repo + host ------------------->|
 | step ends; read the rest; remove step, proxy, network          |
```

1. The list is built before the container starts. An invalid `allowed_hosts`
   entry or settings file fails the start.
2. The runner waits for the proxy's ready line. If network, proxy or join
   fails, it removes what it made, starts no step and says why in the error.
   The run is not recorded, so the same input can start again (SYS-102).
3. The run loop reads refusals while the step runs, and once more after it
   ends. A refusal changes nothing in the run.
4. An interactive run keeps its proxy as long as its container.
5. When the daemon starts, lost runs lose their step container, proxy and
   network. Refusals not yet read are not reported (`ASSUMPTION`).

## A push of a step

1. A lane has a successful run and calls `push_branch` with its logins.
2. The daemon makes its repository, fetches all branches of the remote, then
   the clone's `HEAD` (SYS-61).
3. It scans the commits of `HEAD` that no fetched branch holds.
4. Nothing found: it pushes that commit, as before.
5. Found, or not completed: nothing is pushed, no pull request is opened or
   changed, and `push_branch` returns `PushStopped`.
6. The lane raises the exception of its work item at once, without the
   automatic rerun. `retry` reruns the step with the finding (never the value)
   as new input (SYS-9); `drop` drops the work, as other exceptions do.

## `b42 adopt` (#209)

1. Pick the repository: `--repo`, else the only registered one. Refuse one that
   is not registered.
2. Read the issue in one answer. Refuse a closed issue, a pull request, one
   that cannot be read, and one whose changes cannot be read completely.
   Nothing is written; the exit code is not zero.
3. Write in one transaction (arc42 5).
4. Print the title and body as stored, control characters made visible. Say if
   the issue has neither `bug` nor `feature`, and if recorded work keeps its
   older text because it was taken for a step.

The command records no bug or feature itself. The daemon's next pass does, so
an adopted feature is an `idea` in `later` like any other (SYS-82).

## Intake of an issue (#209)

For each open issue with the label, in the intake of both lanes. The monitor
and Accept list open `bug` issues without these steps: an issue that is not
accepted is still open for them.

1. Read the issue and its adoption, if any.
2. With no adoption: accepted if the owner wrote it and nobody else changed its
   title or body. This check is new with this feature; PR #207 is not on the
   default branch (ADR-0065).
3. With an adoption: accepted if nobody but the owner changed it after
   `changed_at`, and either the owner did or title and body equal the stored
   ones.
4. Accepted: record the text just checked, unless the issue is recorded
   already. Close an item still open that says it is left alone, and clear the
   "told" mark.
5. Not accepted: record nothing, and tell the owner once. The item names the
   issue and `b42 adopt <issue>` (SYS-156), with `--repo` if more than one
   repository is registered.

Step 4 also closes an item that a pass raised while the command ran.

An issue that is recorded already and then edited by someone else takes step 5
too. Its feature or bug keeps the stored title and body and goes on with them,
started or not; the item says so. Only `b42 adopt` replaces the copy, and only
while no step has taken the text (ADR-0065).

## The bug lane takes a text (#209)

1. A tick of a `recorded` bug gets to the reproduce step.
2. In one statement it sets `text_taken_at`, if empty, and reads title and body
   back. The prompt is built from what it read.
3. An adoption committed before that statement is in the prompt. One that comes
   after finds the mark and leaves the copy alone.
4. The run fails with an error and the bug has no row in `step_runs` (a held
   plan window, a failed clone): the lane clears the mark.
5. A failed reproduce that goes back to `recorded` keeps the mark, so the rerun
   works on the same text.

## A change after the adoption (#209)

```text
owner        b42 adopt      Postgres         b42d            author
 |--------------->|-- row ------>|                             |
 |                |              |            GitHub <-- edits body
 |                |              |<-- row ------|              |
 |                |              |   changed after the row: no |
 |<------------------- item: "b42 adopt <issue>" --|           |
 |--------------->|-- new row -->|<-- row ------|              |
 |                |              |<-- record ---|              |
```
