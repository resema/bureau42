# Rehearse each deploy on a second instance

A deploy is tried on a second bureau42 before it touches the live one. The
rehearsal has its own herdr and its own copy of the database, starts and stops
herdr for real, goes to the new build and back, and waits for a heartbeat each
time. A deploy that cannot come up, or cannot go back, is stopped while the
live daemon still runs, and the Inbox says at which step.

Serves: StR-61, StR-62
Reuses: SYS-12, SYS-64, SYS-66, SYS-67

## Assumptions

Time and the hold of new work:

- ASSUMPTION: a rehearsal may take 10 minutes in all, from its dump to the
  removal of the instance. After that it has failed, at the step it was in.
- ASSUMPTION: each heartbeat in it has the 2 minute limit of a deploy.
- ASSUMPTION: the rehearsal runs after the build and before the hold of new
  work. Work goes on meanwhile. Only a passed rehearsal sets the hold.
- ASSUMPTION: after the hold the deploy waits, dumps, tries the migrations and
  switches as today (SYS-64). The rehearsal's dump is its own and is not the
  backup.

What the rehearsal does:

- ASSUMPTION: the steps are, in order: `dump`, `restore`, `empty`,
  `start old`, `stop old`, `start new`, `stop new`, `start old again`,
  `remove`. These are the names the log and the Inbox use.
- ASSUMPTION: there is no migration step of its own. The old build starts on
  the unmigrated copy, and the new build migrates it at `start new`, as on the
  live switch. An old daemon refuses a database that holds a migration it does
  not know. A migration that fails on the emptied copy shows at `start new`;
  on real rows, migrations are still tried after the hold (SYS-64).
- ASSUMPTION: it starts the old build first, so that the new build meets a
  herdr with a session of the old one, as the live switch does. A fault like
  #196 may not show on a herdr that starts empty.
- ASSUMPTION: the rollback restores the rehearsal's dump when a migration ran,
  and empties it again, as the rollback of a deploy restores its backup.
- ASSUMPTION: the rehearsal instance gets a copy of the herdr config of
  bureau42's live instance (`$B42_HOME/herdr/herdr/config.toml`), so that an
  edit there is rehearsed too. Its session and sockets are not copied.

How the rehearsal cannot act:

- ASSUMPTION: no flag in the daemon. The old build would not know a new flag.
  Instead the copy is emptied of repositories and of all work (step runs,
  merge queue, Inbox, deploys, hold) before a daemon starts on it.
- ASSUMPTION: its processes get no GitHub login (an empty `GH_CONFIG_DIR`, no
  token), no Docker (`DOCKER_HOST` leads nowhere), no `claude` for the plan
  usage, and no `B42_SELF_REPO`. With nothing registered and no login it can
  neither push nor merge.
- ASSUMPTION: emptying the step runs matters beyond agent runs. A starting
  daemon marks `running` rows as lost and removes their containers by name,
  which on an untouched copy would hit live runs.
- ASSUMPTION: the rehearsal has its own `B42_HOME`, runs folder, settings file
  and `B42_DATABASE_URL`. It reads no Keychain item and never connects to the
  live database, except to dump it.

Herdr:

- ASSUMPTION: the owner's own herdr (`~/.config/herdr`, its sockets, sessions
  and plugins) is not touched in any way. Neither is bureau42's live herdr
  during the rehearsal. The rehearsal's `XDG_CONFIG_HOME` is under
  `$B42_HOME/rehearsal/` and every inherited `HERDR_*` is removed.

The copy of the database:

- ASSUMPTION: it goes into the test database container (`test-db` in
  `compose.yaml`), which the rehearsal starts if it is not running. A database
  of its own is made and dropped; the container is left running.
- ASSUMPTION: the owner accepts that live's data is in that container for up to
  10 minutes. It has a known password, so an agent container that runs then
  could read it. The live database stays closed (SYS-67).

Failing:

- ASSUMPTION: a rehearsal that cannot run (no Docker, no test database, no
  herdr) counts as failed. No deploy goes on unrehearsed.
- ASSUMPTION: there is no option to skip it. If the running build itself cannot
  restart, `start old` fails and also blocks the deploy that would fix it; that
  one is installed by hand (README, Deploy).
- ASSUMPTION: the deploy that brings this feature live is not rehearsed, since
  the old `b42` runs it.

## Acceptance demo

Run with test builds, a test database and herdr instances of its own, never
the live ones.

### A good build is rehearsed, then goes live

- Given a running instance on build A and a healthy build B
- When the owner runs `b42 deploy B`
- Then the log shows each rehearsal step passing before A stops, B goes live,
  and no rehearsal herdr, folder or database is left

### A build with a migration passes the rehearsal

- Given a running instance on build A and a healthy build B with a new migration
- When the owner runs `b42 deploy B`
- Then A starts in the rehearsal, B migrates the copy, A starts again on the
  restored dump, and B goes live

### A build that starts no daemon never reaches live

- Given a running instance on build A and a build B whose `up` starts no daemon
- When the owner runs `b42 deploy B`
- Then A's heartbeat never pauses, no hold is set, and an Inbox item says that
  the rehearsal failed at `start new`

### A rollback that cannot work never reaches live

- Given build A that starts once but not again after build B, and a healthy B
- When the owner runs `b42 deploy B`
- Then A keeps running and an Inbox item says that the rehearsal failed at
  `start old again`

### The rehearsal acts on nothing

- Given a live database with a registered repository, a queued pull request and
  a `running` step run with its container
- When the rehearsal of a deploy runs
- Then no GitHub write and no agent run happens, the container still runs, and
  the live rows are as the live daemon left them
