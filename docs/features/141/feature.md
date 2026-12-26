# Show when the factory is stuck

The owner learns that bureau42 is stuck without looking for it. `b42 stuck`
reads Postgres once, prints one line for each thing that is stuck and since
when (where there is a time), and says it with its exit code, so that a script
can run it every minute. On 2026-12-26 a deploy question waited 3 h 45 min in
the Inbox and nobody was told.

Serves: StR-1
Reuses: SYS-60, SYS-67

## Assumptions

- ASSUMPTION: the command only reports. Running it every minute and telling the
  owner (cron, a toast, a message) is the script's job and not part of this
  feature.
- ASSUMPTION: a limit is reached at exactly that age: 2, 10, 30 and 30 minutes
  or older. Ages are taken from the database's clock.
- ASSUMPTION: a deploy is under way while the deploy hold (`deploy_hold`) is
  set and is at most 60 minutes old. An older hold is taken for a dead or
  failed deploy and no longer excuses a missing heartbeat.
- ASSUMPTION: a deploy excuses only the daemon's heartbeat. The other three
  checks go on during a deploy.
- ASSUMPTION: a database where the daemon never wrote a heartbeat is stuck,
  unless a deploy is under way. There is no time to name then: the daemon's line
  says `no heartbeat yet` and has no `since`.
- ASSUMPTION: "an Inbox item" is every kind, `permission` and `deploy`
  included, and its age counts from when it was raised. A `deploy` item that a
  newer green `main` replaces starts again at zero.
- ASSUMPTION: "a step has been running" is a step run in state `running`,
  counted from its start, also one started by hand and one that waits for a
  permission.
- ASSUMPTION: "in the merge queue" is an entry `queued`, `updating` or
  `checking`; "a change" is a write to that entry (its `updated_at`). An entry
  that waits behind others or for the owner counts too.
- ASSUMPTION: one thing may give two lines, for example a protected pull
  request that waits for the owner (its Inbox item and its queue entry).
- ASSUMPTION: each line names the thing as SYS-60 does (`demo F54`,
  `demo F54.2`, `demo#16`) and ends with `since YYYY-MM-DD HH:MM` in the host's
  time zone, except the line `no heartbeat yet`. The daemon comes first, then
  Inbox items, steps and queue entries, each oldest first.
- ASSUMPTION: a database that does not answer within 10 seconds cannot be read,
  so that a run every minute never piles up.
- ASSUMPTION: the line about an unreadable database goes to standard output,
  like the other lines, and starts with `cannot read the database:`.

## Acceptance demo

Scenario: nothing is stuck

- Given the daemon runs and no item, step or queue entry is over its limit
- When the owner runs `b42 stuck`
- Then it prints only `nothing is stuck` and ends with exit code 0

Scenario: a question nobody answered

- Given the daemon runs and an Inbox item has had no answer for 10 minutes
- When the owner runs `b42 stuck`
- Then one line names the item and since when, and the exit code is 1

Scenario: the daemon is gone

- Given no deploy is under way and `b42 down` was run over 2 minutes ago
- When the owner runs `b42 stuck`
- Then a line says since when the daemon is silent, and the exit code is 1

Scenario: the daemon never ran

- Given a database with no daemon heartbeat and no deploy under way
- When the owner runs `b42 stuck`
- Then a line says `no heartbeat yet`, with no time, and the exit code is 1

Scenario: the database cannot be read

- Given `B42_DATABASE_URL` points at a port where no database listens
- When the owner runs `b42 stuck`
- Then it says it cannot read the database and ends with exit code 1
