# ADR-0058: A deploy is rehearsed on a second instance first

- Status: proposed (StR-61, StR-62: owner, 2026-12-27; every choice below that
  the owner has not confirmed is `ASSUMPTION`)
- Requirements: SYS-130 to SYS-136
- Design: feature 199
- Adds a step to decision 3 of ADR-0022; the rest of ADR-0022 stands.

## Context

A deploy tried only the migrations. A build whose `b42 up` started no daemon
(#196) was found after the live daemon had stopped, and its rollback failed
too. The owner wants the switch and the rollback tried before anything of the
live instance stops.

## Decision

1. `b42 deploy` rehearses after the build and before the hold (`ASSUMPTION`).
2. The rehearsal is a second instance in `<B42_HOME>/rehearsal/`, with its own
   `B42_HOME`, `HOME`, herdr and database.
3. It runs the same code as the live switch to stop, start and await a
   heartbeat: old build up, down, new build up, down, old build up.
4. Its processes start from an empty environment plus a fixed list, never from
   the environment of the deploy with names removed (`ASSUMPTION`). Their
   `PATH` leads with refusing stand-ins for `gh`, `git`, `docker`, `claude`,
   `codex` and `security`, then a link to `herdr`, then `/usr/bin:/bin`.
5. Its database is a Postgres container made for this one rehearsal, restored
   from a fresh dump, with every table except `_sqlx_migrations` emptied before
   a daemon starts, and again after the restore of the rollback (`ASSUMPTION`).
6. The daemon gets no rehearsal flag (`ASSUMPTION`): the old build would not
   know it.
7. A rehearsal that fails or cannot run ends the deploy. There is no option to
   skip it (`ASSUMPTION`).

## Alternatives

| Alternative | Why not |
| --- | --- |
| A database in `test-db` | its superuser's password is known |
| A flag that stops the daemon acting | the old build ignores it |
| Delete the rows of named tables | a new table with work slips through |
| Remove `HERDR_*` and tokens only | the next secret variable slips through |
| A rehearsal under the hold | work stops for up to 10 more minutes |

## Consequences

- A deploy takes up to 10 minutes longer and needs Docker and room for a second
  herdr and database. Work goes on meanwhile.
- The rehearsal does not find faults that only live rows cause, faults that
  come from the environment of the live daemon, or faults of a herdr session
  that has lived long. Migrations are still tried on live rows after the hold.
- `ASSUMPTION`: #196 would show in the sequence of decision 3. Its cause is not
  known, so this is not shown.
- `ASSUMPTION`: a second herdr server with its own `XDG_CONFIG_HOME` shares no
  socket, session or plugin with the live one or the owner's.
- What a daemon does at start must stay harmless on an empty database. A new
  outward call that needs no row would have to be refused by decision 4.
- A new program that a build needs to come up has to be added to the
  rehearsal's `PATH`. Until then the rehearsal blocks, and the owner installs
  by hand (ADR-0059).
- The deploy that brings this decision live is run by the old `b42` and is not
  rehearsed.
