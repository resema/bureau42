# Build handoff, feature 199, story deploy-rehearses

## State

- `b42 deploy` goes `building`, `rehearsing`, `waiting`, then as before. All of
  it is in `crates/b42/src/deploy.rs`; `rehearsal.rs`, `target.rs` and
  `install.rs` are unchanged.
- Migration `0056_deploy_rehearsing.sql` lets `deploys.state` take
  `rehearsing`.
- A leftover rehearsal is removed right after the deploy lock is taken.
- A failed or impossible rehearsal ends the deploy as `failed`, with no hold,
  and raises the Inbox exception with the `b42 install` command.
- README (Deploy) tells of the rehearsal.
- Here there is no Docker and no herdr. The deploy tests ran with the fake
  `docker` and a stand-in `herdr`; the real-builds part of
  `real_builds_are_rehearsed_with_a_real_herdr_where_both_are_there` did not
  run.

## Assumptions

- ASSUMPTION: `herdr` is the first one on the deploy's own `PATH`. Without one,
  the rehearsal has failed at `database`.
- ASSUMPTION: the last minute of the 10 is kept for `remove`.
- ASSUMPTION: a leftover that cannot be removed at the start is only logged
  there, so that a dead deploy is still finished or undone. The removal is tried
  again before the next rehearsal; if it fails, the deploy has failed at
  `remove`. Without Docker this is the step the item names.
- ASSUMPTION: the home and the program path in the command are quoted only when
  they hold characters that a shell would split or read.
- ASSUMPTION: the Inbox item of a blocked deploy holds the rehearsal's last log
  lines and the log's path, not also the tail of the deploy log.

## Owner answers

none

## Next

- A deploy that does nothing (the commit runs already, or is not found) now
  leaves a log file in `deploys/` with no journal, since the look for a leftover
  opens it.
- The deploy tests take longer, since each deploy rehearses. Their CI limit is
  120 s; watch it with real containers.
- Run the real-builds test where Docker, `herdr` and a built `b42d` are.
