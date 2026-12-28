# Rehearse each deploy on a second instance

A deploy is tried on a second bureau42 before it touches the live one. The
rehearsal has its own herdr and its own copy of the database, starts and stops
herdr for real, goes to the new build and back, and waits for a heartbeat each
time. A deploy that cannot come up, or cannot go back, is stopped while the
live daemon still runs, and the Inbox says at which step. When the owner has
to install a release all the same, one tested command does it by hand.

Serves: StR-61, StR-62, StR-63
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

- ASSUMPTION: the steps are, in order: `database`, `dump`, `restore`, `empty`,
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

- ASSUMPTION: it goes into a Postgres container made for this one rehearsal
  and removed with it, not into `test-db` as the issue says. The superuser of
  `test-db` has a known password and could read every database in it, so a
  password on one database there would protect nothing. (Owner, 2026-12-27:
  no live data behind a known password; a container of its own is allowed.)
- ASSUMPTION: the container has a new random password each time, keeps its data
  in memory and publishes its port on 127.0.0.1 only. The password is in no
  file, command line or log; only the rehearsal's processes get it, in their
  environment. Agent runs go on meanwhile, without it.
- ASSUMPTION: Docker shows that password to whoever may inspect containers. An
  agent container has no access to Docker.
- ASSUMPTION: the dump file of the rehearsal is readable by the owner's user
  only and is removed with the rehearsal.

Failing:

- ASSUMPTION: a rehearsal that cannot run (no Docker, no container, no herdr)
  counts as failed. No deploy goes on unrehearsed.
- ASSUMPTION: `b42 deploy` has no option to skip it. If the running build
  itself cannot restart, `start old` fails and also blocks the deploy that
  would fix it; that one is installed by hand (below).
- ASSUMPTION: the deploy that brings this feature live is not rehearsed, since
  the old `b42` runs it.

Installing by hand:

- ASSUMPTION: it is a command, `b42 install <sha>`, so that it can be tested.
  It takes a release that is already built (`$B42_HOME/releases/<sha>/`; a
  blocked rehearsal leaves one). It holds new work, stops the daemon and its
  herdr, backs up, moves `current`, starts, and waits 2 minutes for a
  heartbeat of that commit. The README documents it.
- ASSUMPTION: only a person runs it, never the daemon or an agent (SYS-66). It
  runs in a session of its own, so that stopping herdr does not stop it.
- ASSUMPTION: it neither rehearses nor waits for running work; a step that runs
  then is cut off. It does set the hold of a deploy before it stops anything,
  so that no new step or merge starts, under the old daemon or the new one,
  until a release beats.
- ASSUMPTION: it backs up the database after the daemon has stopped, and checks
  that the backup restores, since the new build may migrate. So going back
  loses nothing the old daemon wrote, and of what came after the backup no
  more than the rollback of a deploy does (ADR-0022). The price is that
  bureau42 is down while the backup is made. If the backup fails, it starts
  the old release again and lifts the hold.
- ASSUMPTION: without a heartbeat it goes back as a deploy does: the old
  release, and the backup only if a migration ran (SYS-64). If the old one does
  not come up either, it says so and keeps the backup and the hold.
- ASSUMPTION: it ends a deploy that died half way, so that a later `b42 deploy`
  does not undo the hand install. The hand install's hold replaces that
  deploy's. It refuses while a deploy runs.
- ASSUMPTION: the Inbox item of a blocked rehearsal gives the full command with
  both commits, `$B42_HOME/releases/<running sha>/b42 install <new sha>`, and
  says that it skips the rehearsal. When the build itself failed, there is no
  release to name; a failed build never reaches a rehearsal.

## Acceptance demo

Run with test builds, a test database and herdr instances of its own, never
the live ones.

### A good build is rehearsed, then goes live

- Given a running instance on build A and a healthy build B
- When the owner runs `b42 deploy B`
- Then the log shows each rehearsal step passing before A stops, B goes live,
  and no rehearsal herdr, folder, dump or container is left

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

### No known password opens the copy

- Given a rehearsal that holds the copy of the live database
- When another container logs in to it with `b42test` or with no password
- Then the login is refused, and `test-db` holds no copy of live

### A blocked deploy is installed by hand

- Given build A that cannot restart and a deploy of B blocked at `start old`
- When the owner runs the command that the Inbox item gives
- Then A stops, `current` points at B, B beats within 2 minutes, no hold is
  left, and a backup taken after A stopped is in `backups/`

### A hand install of a bad build goes back

- Given a running build A and a built release B that starts no daemon
- When the owner runs `b42 install B`
- Then `current` points at A again, A beats, and the command fails and says why

### Going back after a migration loses no work

- Given build A with a step about to end, and a release B that migrates the
  database but never beats
- When the owner runs `b42 install B` and the step ends before A stops
- Then A beats again with the step's result still there, no step or merge
  started while B ran, and no hold is left
