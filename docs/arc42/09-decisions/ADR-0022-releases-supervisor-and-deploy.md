# ADR-0022: Releases, the supervisor and `b42 deploy`

- Status: accepted (owner, 2026-12-26: G5.Q4 A; G5.Q5 A is `ASSUMPTION`)
- Requirements: SYS-64 to SYS-66
- Design: G5 (block G5.B2)

## Context

The daemon was started from a checkout's build folder, deploys were a script
in `/tmp` that replaced the binaries in place, and nothing restarted the
daemon after a crash. bureau42 is to build itself, so a bad build must not be
able to stop the thing that would undo it.

## Decision

1. Builds live in `<B42_HOME>/releases/<sha>/` (`b42` and `b42d`). The link
   `current` is moved atomically; the last three releases are kept. Everything
   that starts `b42` or `b42d` goes through `current`.
2. The daemon's pane runs `b42 supervise`, which starts `b42d`. It restarts it
   after a crash with pauses of 1 s and 4 s and gives up at the third crash in
   10 minutes (`ASSUMPTION`). A signal or a successful exit ends both. `b42d`
   holds a lock on `<B42_HOME>/daemon.lock` and stops when its supervisor is
   gone, so there are never two.
3. `b42 deploy <sha|--main>` runs in a session of its own. It builds the
   commit from its own clone, holds new steps and merges (a row in
   `deploy_hold`), waits until nothing runs, dumps the database, restores the
   dump into `<db>_try` and applies the new migrations there, then switches.
4. A healthy build writes a heartbeat with its commit within 2 minutes. Else
   the old build comes back. If a migration ran, the dump is restored next to
   the database and the two are renamed; the broken one stays as `<db>_failed`
   until the next rollback.
5. The journal `deploys/journal.json` is written before each step and mirrored
   into `deploys`. It is a file because a rollback puts the database back.
6. A green `main` of the repository named in `B42_SELF_REPO` raises one Inbox
   item of kind `deploy`. Only `approve` or a person's command deploys.

## Crash points

Running `b42 deploy` again reads the journal. All steps can be repeated.

| Journal says | What may be true | Again |
| --- | --- | --- |
| `building` | a partial release | give up, then start afresh |
| `waiting`, `backup`, `trial` | hold set, maybe `<db>_try` | lift, drop, start afresh |
| `switching` | daemon stopped, `current` old or new | finish: stop, switch, start |
| `checking`, new build beats | hold still set | lift the hold, `done` |
| `checking`, no beat | new build broken | switch once more, then roll back |
| `rolling_back` | `current` new or old | stop, switch back |
| `rolling_back` | live database has the new migrations | restore |
| `rolling_back` | no live database, only `<db>_restore` | rename it |
| `rolling_back` | old build does not beat | stay, keep the hold, tell |
| `rolling_back` | database back, `dump` empty | no second restore |
| `done`, `failed`, `rolled_back` | nothing open | a new deploy |

## Consequences

- Deploy uses `pg_dump` and `pg_restore` in the database's container
  (`B42_DB_CONTAINER`, default `bureau42-v2-db-1`) and `cargo` (`B42_CARGO`).
- The first release is installed by hand (README, Deploy).
- If the new `b42` itself is broken and the deploy process died, the deploy is
  finished with the old one: `releases/<old sha>/b42 deploy --main`.
- A rollback loses what was written after the backup: with the hold set, only
  intake and the heartbeat, which the old build reads again from GitHub.
- A build that turns unhealthy after its first heartbeat is not rolled back;
  the supervisor gives up and the pane says why.
- After a deploy that went live, `<B42_HOME>/backups/` keeps the last 10
  dumps.
- Deploy reaches the database as `b42` does (SYS-67): the release's `b42`
  reads the Keychain itself, and `pg_dump` logs in inside the container.
