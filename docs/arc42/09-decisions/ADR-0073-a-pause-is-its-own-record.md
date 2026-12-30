# ADR-0073: A pause is its own record, judged where new work starts

- Status: proposed (feature #234). The intent is approved; every line marked
  `ASSUMPTION` is not confirmed by the owner
- Requirements: StR-101, StR-102; SYS-12, SYS-64, SYS-170 to SYS-176

## Context

The owner wants to stop bureau42 from starting new work, at once and without a
deploy. The deploy hold already holds step runs and queue entries, but it is one
row that a deploy overwrites when it sets it and deletes when it lifts it,
whoever wrote it. A deploy's rollback also replaces the whole database with its
backup, so anything written to Postgres after the backup is lost.

## Decision

1. A pause is a row of its own table (`pauses`, `ASSUMPTION`: name). The open
   pause is the one row not yet resumed; the database allows at most one. Ended
   pauses stay (`ASSUMPTION`). Deploy code never writes or clears it, except to
   carry it over (point 4).
2. It is judged where the deploy hold is judged: in `run_step`, before cloning
   and again in the reservation transaction; in the queue's claim; and in the
   story scheduler before it gives a slot.
3. `pause` takes the plan window's lock, as setting a deploy hold does. So no
   run is recorded and no entry is claimed after `b42 pause` has returned. A
   refused run is the same wait as under a deploy hold.
4. A rollback that restores the backup copies `pauses` from the replaced
   database into the restored one. It does so after the live database was
   renamed away and before the restored one takes its name. In between there is
   no live database, so a `pause` or `resume` then fails with an error and is
   never lost without one (`ASSUMPTION`).

## Not chosen

- A second row or a kind column in `deploy_hold`: `set` and `lift` would have to
  tell the two apart, and an older build deletes every row when it lifts.
- A file under `B42_HOME`, as the deploy journal: it would survive a restore by
  itself, but SYS-170 keeps the pause in Postgres, and it could not share the
  lock with the reservation.
- `b42 down`: it ends what runs, and intake, CI reads and the Inbox with it.
- A check in each lane: every lane added later would have to know it.

## Consequences

- Good: one rule covers every lane and every agent run, also later ones.
- Good: a deploy's hold and a pause cannot end each other.
- Bad: every place that starts new work asks two questions, the pause and the
  hold.
- Bad: a later migration that changes `pauses` must keep the columns of the
  releases it can roll back to, so that the copy works (`ASSUMPTION`).
- Bad: a release from before this feature ignores the pause (`ASSUMPTION`: not
  covered).
- Extends ADR-0022 (the rollback). Replaces no ADR.
