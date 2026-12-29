# Cut handoff, feature 199

## State

- Cut again: the feature branch held only the Design commit, nothing of run
  401.
- `docs/features/199/stories.toml` has five stories:
  1. `target`: the shared stop, start, heartbeat, dump and restore.
  2. `rehearsal-instance`: the second instance that cannot act, and removal.
  3. `rehearsal-run`: the steps and the deadline.
  4. `install`: `b42 install <sha>`.
  5. `deploy-rehearses`: the wiring; the acceptance demo passes here.
- Order: 1, 2, then 3 and 4 side by side, then 5.
- `install` comes before the wiring, so the command that a blocked deploy
  names exists when deploys start to block.
- Only the plan and this handoff changed. No code or tests were run.

## Assumptions

- ASSUMPTION: run 401 left no plan anywhere that used story numbers, so this
  plan numbers from 1.
- ASSUMPTION: the three tests in `crates/b42/tests/deploy.rs` fail once the
  deploy rehearses, since their fake releases reach the database with `docker`,
  which a rehearsal refuses. This was read from the code, not run.
- ASSUMPTION: `b42 install` can keep its `by_hand` mark outside the public
  fields of `Journal`, so the existing test that builds a `Journal` compiles.
- ASSUMPTION: the target built in story 1 is enough for `install` as it is, so
  `install` does not list `target.rs`, which `rehearsal-run` may change.
- ASSUMPTION: no story needs a new dependency.
- ASSUMPTION: the assumptions of `feature.md`, ADR-0058 and ADR-0059 hold.

## Owner answers

- Owner's note on this step: use the result of run 401 if it is on the feature
  branch, otherwise cut again. It was not there, so this is a new cut.
- Owner, 2026-12-27, as recorded in the shape handoff: the copy of live goes
  behind no known password; a tested hand install is part of the feature.

## Next

- Most stories touch paths under `ask` in `bureau42.toml` (`deploy*`, a
  migration), so their merges wait for the owner's word.
- No story finds the cause of #196. It stays unknown whether the rehearsal
  would have caught it; check this against bug #196.
- To verify on the host, as Design said: a second herdr server beside the live
  one, `b42 up` with the short `PATH`, and no Docker in agent containers.
  Story 5's real-herdr test passes without running where herdr or Docker is
  missing.
- The deploy that brings this feature live is not rehearsed.
