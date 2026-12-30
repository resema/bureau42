# Design handoff, feature 199

## State

- Added ADR-0058 (rehearsal on a second instance) and ADR-0059 (`b42 install`),
  both `proposed`.
- Changed arc42 sections 5, 6 and 8 and added section 7.
- Only documents changed. No code, tests or experiments were written or run.
- Shape: one "target" (home, environment, database, container) carries stop,
  start, heartbeat, dump and restore for both the live switch and the
  rehearsal. New journal state `rehearsing` needs one migration. A hand
  install shares the deploy's journal, marked `by_hand`.

## Assumptions

- ASSUMPTION: a rehearsal takes at most 10 minutes, the last one kept for
  removal, and runs after the build and before the hold of new work.
- ASSUMPTION: it cannot act without a daemon flag: every table but
  `_sqlx_migrations` is emptied, its environment starts empty, and refusing
  stand-ins hide `gh`, `git`, `docker`, `claude`, `codex` and `security`.
- ASSUMPTION: the owner's herdr and the live herdr are not touched; the
  rehearsal has its own `HOME` and `XDG_CONFIG_HOME`.
- ASSUMPTION: a second herdr server shares nothing with the others.
- ASSUMPTION: the sequence old, new, old would have shown #196.
- ASSUMPTION: a failed `remove` blocks the deploy.
- ASSUMPTION: the container uses the live container's image, so that dump and
  restore versions match.
- ASSUMPTION: `b42 install` may be given the running commit, and undoes a dead
  deploy that had switched before it starts.
- ASSUMPTION: agent containers have no access to Docker.
- ASSUMPTION: the other choices are marked in the ADRs and arc42 sections.

## Owner answers

As recorded in the shape handoff, owner, 2026-12-27:

- (A) Live data must not sit behind a known password. Used: a container of its
  own with a random password.
- (B) A tested hand install is part of the feature, and the Inbox item of a
  blocked rehearsal says how to use it. Used: ADR-0059.

## Next

For the owner:

- The rehearsal is weaker than the live switch in three ways: the copy is
  emptied, the environment is clean, and its herdr is young. A fault from any
  of these passes it. The cause of #196 is unknown, so it is not shown that
  the rehearsal would have caught it.

For Cut and Build:

- Find the cause of #196 (bug #196) and check it against ADR-0058, decision 3.
- Verify on the host: a second herdr server beside the live one, `b42 up` with
  the short `PATH`, and that no agent container reaches Docker.
- `crates/b42/src/deploy.rs` runs commands with a blocking `status()`; the
  rehearsal's deadline needs a kill of the process group.
- `resume` in `deploy.rs` must branch on `by_hand`: a `switching` install with
  the old `current` must back up again, not go straight to `go_live`.
- The tests in `crates/b42/tests/deploy.rs` need fakes that work in a
  rehearsal; their `b42d` reaches its database through `docker exec`, which
  the stand-ins refuse unless the test's added `PATH` or variables say
  otherwise.
- The README (Deploy) needs the rehearsal and `b42 install`.
