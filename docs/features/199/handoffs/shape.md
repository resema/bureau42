# Shape handoff, feature 199

## State

- `docs/features/199/feature.md` has the vision, assumptions and nine
  acceptance scenarios.
- Rerun on the Check step's finding (hand install against ADR-0022): it now
  holds new steps and merges, stops the daemon and only then backs up, and
  lifts the hold once a release beats. SYS-137, the hand-install assumptions
  and the scenarios are changed.
- Rerun on the owner's note of 2026-12-27:
  - (A) The copy of live goes into a Postgres container of its own for each
    rehearsal, with a random password, not into `test-db`. The assumption that
    the owner accepts the exposure is gone. SYS-131 and SYS-136 are changed.
  - (B) A tested hand install, `b42 install <sha>`, is part of the feature.
    The Inbox item of a blocked rehearsal gives the command. Added StR-63 and
    SYS-137; SYS-134 is changed.
- Added by this feature: StR-61 to StR-63 and SYS-130 to SYS-137. Reused
  SYS-12, SYS-64, SYS-66 and SYS-67 unchanged.
- Only documents changed; no code or tests were written or run.

## Assumptions

- ASSUMPTION: a rehearsal takes at most 10 minutes and runs before the hold of
  new work.
- ASSUMPTION: it cannot act because its database holds no repositories and no
  work and its processes have no GitHub login, Docker or `claude`; no flag.
- ASSUMPTION: neither the owner's herdr nor bureau42's live herdr is touched.
- ASSUMPTION: it starts the old build first, then the new, then the old; the
  new build migrates the copy when it starts.
- ASSUMPTION: a container of its own answers (A); a random password on a
  database inside `test-db` would not, since its superuser's password is known.
- ASSUMPTION: the hand install is a `b42` command, not a shell recipe.
- ASSUMPTION: beyond the four steps of the owner's note, it holds new work,
  backs up once the daemon has stopped, goes back when no heartbeat comes, and
  ends an unfinished deploy.
- ASSUMPTION: a longer stop while the backup is made is better than losing
  what was written after a backup of a running daemon.
- ASSUMPTION: the rest is listed in `feature.md`.

## Owner answers

Owner, 2026-12-27, note on the previous result:

- (A) Live data must not sit readable behind a known password: a random
  password per rehearsal or a container of its own, or no new agent run while
  it holds live data. Used: a container of its own with a random password.
- (B) Make a tested hand install part of this feature (stop, replace
  `current`, start, wait for the heartbeat) and say in the Inbox item of a
  blocked rehearsal how to use it. Used as SYS-137 and SYS-134.

## Next

For the owner at T1:

- The issue names the test database container; the draft uses a container of
  its own instead, for the reason above.
- A hand install does not wait for running work: a step that runs is cut off.
  bureau42 is also down while its backup is made and checked.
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
  host (its token may be in the Keychain), that herdr runs a second server
  beside the live one without sharing anything, and that no agent container
  has access to Docker.
- Emptying the copy means faults that only real rows cause are not found by the
  rehearsal. The deploy's own trial still runs the migrations on real data,
  after the hold (SYS-64).
- `b42d` runs its migrator at start and nothing sets `ignore_missing`: no build
  may start on a copy that a newer build migrated. The same holds for going
  back after a hand install.
- `crates/b42/src/deploy.rs` already has the stop, switch, start, heartbeat and
  rollback steps for SYS-137. An unfinished journal must be ended, or the next
  `b42 deploy` resumes it. Its order differs: a deploy backs up while the
  daemon runs, after waiting; a hand install backs up after the stop.
- A hand install that dies half way leaves the hold set. Design has to say how
  a second run finishes or undoes it.
- The README (Deploy) and ADR-0022 need the hand install. Its first-install
  `ln -s` does not move an existing `current`.
