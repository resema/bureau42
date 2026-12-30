# Test handoff, feature 199, story rehearsal-instance

## State

- Added 11 tests in `crates/b42/tests/rehearsal.rs`. All 11 fail on `todo!()`.
  The other 189 tests of `b42` pass. No crate depends on `b42`.
- Stubs: `crates/b42/src/rehearsal.rs` (new: `Rehearsal`, `check_apart`,
  `remove`) and `pub mod rehearsal;` in `crates/b42/src/lib.rs`.
- There is no Docker here. Five tests need it: `database_makes_…`,
  `the_password_…`, `no_known_password_…`, `dump_restore_and_empty_…` and
  `remove_leaves_no_container_…`. They call `folder` first, then skip without
  the test database's container. Their Docker part has never run.
- The other six need no Docker. They passed against a temporary implementation
  of `folder`, `environment`, `check_apart` and `remove`, which was then
  replaced by the stubs. It is not committed.
- The database seeding of the Docker tests ran against a real Postgres.
- Demo: "No known password opens the copy" is covered by
  `no_known_password_opens_the_copy_from_another_container`. "The rehearsal
  acts on nothing" needs the whole deploy (story `deploy-rehearses`); here its
  parts are the environment, the stand-ins, the empty copy and the live rows.

## Assumptions

- ASSUMPTION: the API is the one in the stubs. `folder`, `environment` and
  `check_apart` are public beyond the five steps, so that they are tested
  without Docker.
- ASSUMPTION: `Rehearsal::new` gets the live `Target`; its `home`, `database`,
  `container` and `log` are the live ones. Both builds are in
  `<home>/releases/<sha>/`, the herdr config in
  `<home>/herdr/herdr/config.toml`.
- ASSUMPTION: the rehearsal's deadline is `live.deadline`, also the one of the
  returned target. No test sets one.
- ASSUMPTION: `database` returns the rehearsal's target: home
  `<home>/rehearsal`, `Environment::Only(environment(url))`, container
  `b42-rehearsal-<id>`, dump `<home>/rehearsal/live.dump`, the live log, and a
  database at `127.0.0.1` named as the live one. `url` is its
  `B42_DATABASE_URL` and holds the password as it is, or so that it contains
  it unescaped.
- ASSUMPTION: the label's value is the live home as given, not the folder.
- ASSUMPTION: the password is at least 16 characters and reaches the container
  as `POSTGRES_PASSWORD`, by `-e POSTGRES_PASSWORD` without a value.
- ASSUMPTION: `docker` and `b42` are found as the target finds them, `docker`
  through `PATH`. The tests put a fake or a noting `docker` first on it.
- ASSUMPTION: the fixed list is exactly the names of arc42 05. `USER`,
  `LOGNAME`, `TERM`, `LANG`, `TZ` and `TMPDIR` are there when the deploy has
  them (the tests set all six). `PATH` is `<folder>/bin:/usr/bin:/bin`.
- ASSUMPTION: `GH_CONFIG_DIR` is empty as a value, or a folder that is empty or
  missing. `B42_CONFIG` names a file that is not there.
- ASSUMPTION: each stand-in's output has "rehears" and "refus" in it.
- ASSUMPTION: "the database equals the live one" means the same host, port and
  database name. Links are followed for home and herdr directory.
- ASSUMPTION: `remove` reads only `live.home` and `live.log`. With `current`
  there, it runs that release's `b42 down` with `B42_HOME` = the folder. It
  also runs `<folder>/bin/herdr server stop` itself, with the folder's
  `XDG_CONFIG_HOME` and none of the deploy's `GH_TOKEN` or `HERDR_*`, since a
  leftover may have no release.
- ASSUMPTION: `remove` with nothing left, or a second time, succeeds.
- ASSUMPTION: the "live" container of the tests is the test database's, as in
  `deploy.rs`.

## Owner answers

none

## Next

- Implement the stubs; add private fields to `Rehearsal` as needed.
- Run `crates/b42/tests/rehearsal.rs` where Docker is. The login test reaches
  the rehearsal's container by its address on its own Docker network.
- The fake `herdr` of the tests answers every command with success and no
  output. Its socket is the file `<folder>/herdr/herdr/herdr.sock`.
- `release::switch` wants both `b42` and `b42d` in a release.
