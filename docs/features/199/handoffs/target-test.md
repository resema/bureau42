# Test handoff, feature 199, story target

## State

- Added 10 tests in `crates/b42/tests/target.rs`. All fail on `todo!()`.
- Stubs: `crates/b42/src/target.rs` (`Environment`, `Target` and its methods
  `stop`, `start`, `now`, `await_beat`, `dump`, `restore`) and
  `pub mod target;` in `crates/b42/src/lib.rs`.
- The tests passed 10 of 10 against a throwaway implementation, which was
  then replaced by the stubs again. It is not committed.
- The other 1310 tests of the workspace pass (4 skipped). There is no Docker
  here, so the tests in `crates/b42/tests/deploy.rs` that need it pass without
  running.
- No acceptance demo scenario is this story's; story 5 makes them pass.

## Assumptions

- ASSUMPTION: the API is the one in the stubs. `dump` is the path of the dump,
  `log` the file that gets the output of `b42` commands.
- ASSUMPTION: `Environment::Deploy(list)` is the deploy's environment without
  `B42_DEPLOY_WORKER`, plus `B42_HOME` = `home`, plus the list.
- ASSUMPTION: `Environment::Only(list)` adds nothing, not even `B42_HOME`.
- ASSUMPTION: `start` only runs `<release>/b42 up`; the heartbeat is `now`
  and `await_beat`. `stop` runs `down` and waits for `daemon.lock`.
- ASSUMPTION: the caller says which release folder `start` and `stop` use.
- ASSUMPTION: `restore` creates the database and fills it from `dump`.
- ASSUMPTION: a command killed at the deadline, and a database call that the
  deadline ends, return an error within 5 s after it.
- ASSUMPTION: the deadline kills at once or soon enough for a command that
  ignores SIGTERM to be gone within those 5 s.

## Owner answers

none

## Next

- `deploy.rs` must use the target for the live instance, with
  `Environment::Deploy(settings.env)`, `deadline: None` and the dump in
  `backups/`. No test here can tell; the deploy tests hold its behaviour, but
  run them where Docker is.
- `deploy` also runs `b42 migrate --database <trial>`, `git` and `cargo`.
  Only `b42` belongs to the target; add methods there as needed.
- Some tests run themselves again as a child process, to set `PATH` (a fake
  `docker`) or variables. So `docker` must be found through `PATH`.
- The `docker` processes must get neither the list of `Environment` nor its
  emptiness.
