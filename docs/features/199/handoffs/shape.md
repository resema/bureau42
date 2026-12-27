# Shape handoff, feature 199

## State

- Drafted `docs/features/199/feature.md` with vision, assumptions and five
  acceptance scenarios.
- Rerun after a Check finding: the rehearsal migrated its copy before the old
  build started on it, so every deploy with a migration would have failed. Now
  the old build starts on the unmigrated copy and the new build migrates it at
  `start new`. The `migrate` step is gone; SYS-132 is changed to match.
- Added StR-61 and StR-62, and SYS-130 to SYS-136. Reused SYS-12, SYS-64,
  SYS-66 and SYS-67 unchanged.
- No code and no tests changed; nothing was run.
- Today's deploy (`crates/b42/src/deploy.rs`) tries only the migrations on a
  copy before the switch.

## Assumptions

- ASSUMPTION: a rehearsal takes at most 10 minutes and runs before the hold of
  new work.
- ASSUMPTION: it cannot act because its database holds no repositories and no
  work and its processes have no GitHub login, Docker or `claude`; no flag.
- ASSUMPTION: neither the owner's herdr nor bureau42's live herdr is touched.
- ASSUMPTION: it starts the old build first, then the new, then the old.
- ASSUMPTION: the new build migrates the copy when it starts; there is no
  migration step of its own.
- ASSUMPTION: a rehearsal that cannot run blocks the deploy, with no skip.
- ASSUMPTION: the rest is listed in `feature.md`.

## Owner answers

none. Only the issue was used (owner, 2026-12-27).

## Next

For the owner at T1:

- The copy of live's data sits in the test database container, which has a
  known password, for up to 10 minutes. An agent container could read it then.
- With no skip option, a running build that cannot restart also blocks the
  deploy that would fix it; that fix is installed by hand.
- The deploy that brings this feature live is not itself rehearsed.

For Design:

- A starting daemon removes the containers of `running` rows
  (`crates/b42-runner/src/lost.rs`). Empty the copy before any daemon starts,
  and again after a restore.
- The old build must be kept from acting too, so a flag only the new build
  knows is not enough.
- The cause of #196 is not known from the issue or the documents read. Check
  that the rehearsal's sequence would have shown it.
- Not verified: that an empty `GH_CONFIG_DIR` leaves `gh` with no login on the
  host (its token may be in the Keychain), and that herdr runs a second server
  beside the live one without sharing anything.
- Emptying the copy means faults that only real rows cause, at start or in a
  migration, are not found by the rehearsal. The deploy's own trial still runs
  the migrations on real data, after the hold (SYS-64).
- `b42d` runs its migrator at start (`crates/b42d/src/main.rs`) and nothing
  sets `ignore_missing` (`crates/b42-store/src/lib.rs`): no build may start on
  a copy that a newer build migrated.
