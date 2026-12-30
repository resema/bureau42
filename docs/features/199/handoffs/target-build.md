# Build handoff, feature 199, story target

## State

- `crates/b42/src/target.rs` holds `Target`: `stop`, `start`, `now`,
  `await_beat`, `dump` and `restore`. No `todo!()` is left.
- `deploy.rs` uses it for the live instance, with `Environment::Deploy`, no
  deadline and the dump in `backups/`. `migrate` on the trial copy also runs
  the release's `b42` through the target.
- The public fields of `Settings` and `Journal` are unchanged. `git` and
  `cargo` stay in the deploy and share the target's command runner.
- `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- The workspace tests pass: 1320 run, 1320 passed, 4 skipped. There is no
  Docker here, so the deploy tests that need it passed without running. The
  deploy's use of the target is therefore not proven by a run here.
- The CI output given to this step showed only Postgres log lines and runner
  cleanup. I found no failing test or error of the build in it.

## Assumptions

- ASSUMPTION: only a command that still runs at the deadline is killed. What a
  command that ended left behind (the daemon of `b42 up`) stays.
- ASSUMPTION: after the deadline, no further command is started.
- ASSUMPTION: the deadline also ends the wait of `stop` for `daemon.lock`,
  which otherwise stays at 60 s.
- ASSUMPTION: "database call" means the calls of the target. The deploy's own
  calls have no deadline, as the live target has none.

## Owner answers

none

## Next

- Killing `docker exec` kills the client only. `pg_dump` or `pg_restore` may
  go on inside the container. The rehearsal should remove or restart its own
  container after a deadline.
- A database call ended at the deadline is dropped on the client side. The
  server may still finish it, so clean-up should not rely on it being undone.
- With a deadline, a command has a process group of its own. A Ctrl-C or a
  kill of the caller's group does not reach it. A process that starts a
  session of its own also escapes the group kill.
- `dump` creates the file with the default mode, as the deploy did. The
  rehearsal's `live.dump` needs mode 0600: create it with that mode first.
- Run `crates/b42/tests/deploy.rs` where Docker is.
