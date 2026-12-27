# Show when the factory is stuck

The owner learns that bureau42 is stuck without looking for it. An observer
in `b42 supervise`, outside the daemon, looks every minute, shows on the daemon
pane what became stuck and what cleared, and raises an Inbox item for it.
`b42 stuck` prints the same look once and says it with its exit code. On
2026-12-26 a deploy question waited 3 h 45 min in the Inbox and nobody was told.

Serves: StR-1, StR-2
Reuses: SYS-10, SYS-11, SYS-30, SYS-60, SYS-65, SYS-67

## Assumptions

What is stuck (the command and the observer):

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
  included, except the observer's own items. Its age counts from when it was
  raised. A `deploy` item that a newer green `main` replaces starts again at
  zero.
- ASSUMPTION: "a step has been running" is a step run in state `running`,
  counted from its start, also one started by hand and one that waits for a
  permission.
- ASSUMPTION: "in the merge queue" is an entry `queued`, `updating` or
  `checking`; "a change" is a write to that entry (its `updated_at`). An entry
  that waits behind others or for the owner counts too.
- ASSUMPTION: one thing may give two lines, for example a protected pull
  request that waits for the owner (its Inbox item and its queue entry).

The command `b42 stuck`:

- ASSUMPTION: each line names the thing as SYS-60 does (`demo F54`,
  `demo F54.2`, `demo#16`) and ends with `since YYYY-MM-DD HH:MM` in the host's
  time zone, except the line `no heartbeat yet`. The daemon comes first, then
  Inbox items, steps and queue entries, each oldest first.
- ASSUMPTION: a database that does not answer within 10 seconds cannot be read,
  so that a run every minute never piles up.
- ASSUMPTION: the line about an unreadable database goes to standard output,
  like the other lines, and starts with `cannot read the database:`.

The observer:

- ASSUMPTION: its sign of life is one short line at every look, with the time
  and the number of stuck things.
- ASSUMPTION: its first look is one minute after `b42 supervise` starts, so
  that a daemon that is just starting is not reported.
- ASSUMPTION: after three crashes of `b42d`, `b42 supervise` still starts it no
  more (SYS-65) but stays in the pane and goes on observing. It ends on a
  signal, then with exit code 1.
- ASSUMPTION: it ends when `b42 supervise` ends: at `b42 down`, at a signal and
  when `b42d` ends with success. Nothing observes then.
- ASSUMPTION: when it starts, it shows a line for each thing that is stuck
  already, also one an earlier observer showed. It raises no second item.
- ASSUMPTION: every item of this feature is information with the one answer
  `ok`. Some answers of other items do act: `drop` or `send back` on a
  protected pull request fails its queue entry (`drop` also closes the pull
  request), and `approve` on a `deploy` item starts a deploy, which restarts the
  daemon. The observer's own items offer no choice because the observer repairs
  nothing and writes only its own items, so it has nothing to carry out on an
  answer. An action such as "restart the daemon" would be new work outside this
  feature.
- ASSUMPTION: "no new item about an item" also covers a step or queue entry
  that waits for an open Inbox item (a permission, a protected path): the pane
  shows it, and no item is raised.
- ASSUMPTION: after the owner answered `ok`, the same thing raises no new item
  while it stays stuck. When it cleared and gets stuck again, it is new.
- ASSUMPTION: an item that closes by itself stays in the answered list with a
  note that says the thing cleared. It does not count as an owner touch
  (SYS-43).
- ASSUMPTION: while the database cannot be read, the observer calls nothing
  cleared.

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

Scenario: the observer shows that it is alive

- Given `b42 up` has run and nothing is stuck
- When the owner watches the daemon pane for 3 minutes
- Then a new observer line with the time appears every minute

Scenario: a hanging daemon

- Given `b42 up` has run and no deploy is under way
- When the owner freezes the daemon with `kill -STOP` for 4 minutes
- Then the pane shows the daemon stuck, and the Inbox has one item with `ok`

Scenario: the daemon comes back

- Given the item about the frozen daemon is still unanswered
- When the owner lets the daemon go on with `kill -CONT`
- Then the pane shows it cleared, and the item closes by itself

Scenario: a daemon that keeps crashing

- Given `b42 up` has run and no deploy is under way
- When the owner kills `b42d` with `kill -9` three times within 10 minutes
- Then within 4 minutes the pane and the Inbox say that the daemon is stuck

Scenario: a waiting question raises no second item

- Given `b42 up` has run and an Inbox item has had no answer for 9 minutes
- When the owner watches the daemon pane for 3 minutes
- Then one line shows that item as stuck, and no item about it is raised

Scenario: the observer cannot read the database

- Given `b42 up` has run
- When the owner stops the database for 2 minutes
- Then the pane says it cannot read it, and no line calls anything cleared
