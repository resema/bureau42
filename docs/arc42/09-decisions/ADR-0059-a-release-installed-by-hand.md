# ADR-0059: A release can be installed by hand

- Status: proposed (StR-63 and a tested hand install: owner, 2026-12-27; every
  choice below that the owner has not confirmed is `ASSUMPTION`)
- Requirements: SYS-137, SYS-134
- Design: feature 199
- Adds a second way to switch `current` beside decision 3 of ADR-0022.

## Context

A rehearsal can block the deploy that would repair the running build. The
owner needs a way past it that is tested, not a recipe typed by hand.

## Decision

1. `b42 install <sha>` installs a built release. A person runs it; no code of
   bureau42 calls it. It runs in a session of its own, as a deploy does.
2. It takes the deploy lock, so it refuses while a deploy runs.
3. Its order is: hold, stop, back up and check the backup, switch `current`,
   start, await the heartbeat. It neither rehearses nor waits for running work
   (`ASSUMPTION`).
4. It uses the journal of a deploy, marked `by_hand`, and the same start,
   rollback and restore code. So `b42 deploy` and `b42 install` can both finish
   what either left.
5. `current` moves only after the journal names a backup that has been
   restored once (`ASSUMPTION`).
6. It may be given the running commit: it then backs up and restarts it
   (`ASSUMPTION`).

## An unfinished deploy

`install` ends it before it starts its own (`ASSUMPTION`):

| The dead deploy | `install` does first |
| --- | --- |
| had not switched | drops `<db>_try` and a rehearsal |
| is healthy: new build beats | closes it as `done` |
| had switched | stops; restores if a migration ran; `current` back |
| died between the two renames | finishes the rename, then as above |

The old journal is replaced only after this, so a run that dies here is
repeated by the next.

## Crash points of an install

| Journal says `by_hand` and | What may be true | Again |
| --- | --- | --- |
| `switching`, `current` old | stopped or not, no new build ran | from stop |
| `switching`, `current` new | the backup is checked | start, check |
| `checking` or `rolling_back` | as for a deploy | as ADR-0022 |

## Consequences

- bureau42 is down while the backup is made and checked. Nothing the old daemon
  wrote is lost by going back.
- A step that runs is cut off and is marked lost by the next daemon.
- A backup that fails starts the old release again and lifts the hold.
- Going back keeps the hold and the backup when the old release does not beat
  either, as ADR-0022 does.
- The Inbox item of a blocked rehearsal gives the command with the full path of
  the running release's `b42`. A release with no `install` cannot be given
  this command; only releases older than this decision lack it.
