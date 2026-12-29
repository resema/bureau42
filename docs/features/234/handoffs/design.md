# Handoff: Design #234

## State

- Added `docs/arc42/09-decisions/ADR-0073-a-pause-is-its-own-record.md`.
- Added the pause to arc42 05 (blocks, `pauses` table, `pause.rs`), 06 (pause
  and resume, deploy and rollback, `b42 stuck`) and 08 (holds, access, what is
  shown, tests). Sections 3, 7 and 4 are unchanged.
- The design: a `pauses` table of its own, judged beside the deploy hold in
  `run_step`, the queue's claim and the story scheduler, under the plan
  window's lock. A rollback that restores the backup copies `pauses` between
  the two renames.
- Code and docs disagreed: arc42 08 "Holds on new runs" said the merge queue is
  not held, but `claim` in `crates/b42-queue/src/engine.rs` holds it under a
  deploy. I corrected the paragraph to what the code does.
- arc42 also describes a bug put first (ADR-0043) and the deciding run of auto
  mode. I found no code for either on this branch (only the auto mode tables).
  The design states how a pause meets them.
- Nothing was run or tested. No code, requirement or feature document changed.
- Rerun after Check, all three findings taken:
  - arc42 05 "What it waits for" now lists the pause first, before the deploy's
    hold, and says who builds it.
  - arc42 08 "A pause" now states the change the deciding run of #179 needs, so
    a pause leaves no `auto_left` row.
  - arc42 08 "Who may" no longer says step containers cannot reach the live
    database. Only the password keeps them out; SYS-100 is not built.
- `stories.toml` is unchanged: it has no story for either change above.

## Assumptions

- ASSUMPTION: all names (`pauses`, `pause.rs`, `carry_over`,
  `RunnerError::Paused`).
- ASSUMPTION: a `pause` or `resume` during the few seconds of a rollback's two
  renames fails with an error and has to be given again.
- ASSUMPTION: a later migration that changes `pauses` keeps the columns of the
  releases it can roll back to.
- ASSUMPTION: the lanes already take a refused run as a wait at every point,
  the automatic rerun after a failed run included; they do so for a deploy's
  hold, which is short, and I did not check each lane.
- ASSUMPTION: the status line cuts the note at 40 characters and shows the
  pause after the daemon.
- ASSUMPTION: the board's confirmation is the `enter` of the one prompt line.
- ASSUMPTION: the login name comes from the host's user, `unknown` if none.
- ASSUMPTION: a process on the host that runs as the owner, the plan chat
  included, could pause or resume; nothing prevents it.
- ASSUMPTION: the assumptions of `feature.md` hold, except where its "No agent
  step can reach either (SYS-67, SYS-100)" relies on SYS-100, which is not
  built. The database password alone keeps a step out.
- ASSUMPTION: the changes to stories of #188 and #179 stated in arc42 05 and 08
  may be made; neither plan was edited.

## Owner answers

none

## Next

- For the owner and Cut: two planned stories of other features must change.
  #188 `first-rule` names the pause as the first wait (arc42 05). #179 `pass`
  and `decide-run` leave no `auto_left` row on a pause refusal (arc42 08). Their
  `stories.toml` files do not say so yet.
- For Cut: check again whether `first.rs` or the deciding pass is on the default
  branch. If so, this plan needs a story for that part: after `record` for
  `first.rs`, after `runs` for the pass.
- For the owner: `feature.md` cites SYS-100 as keeping steps from the pause. It
  is not built; today the database password does that.
- For the owner: if bureau42 is still stopped by the hand-written `deploy_hold`
  row, the deploy of this feature overwrites and then deletes it, and the lane
  starts again before `b42 pause` can be used. Run `b42 pause` right after that
  deploy, or expect work to start.
- For the owner: the feature needs a migration, which is an `ask` path.
- For Cut: the acceptance demo needs the runner, the queue and the scheduler
  refusals together; the board key, the shown lines, `stuck` and the rollback
  copy can be built apart, after `pause.rs` and its migration.
- For Build: test that a run that fails while paused is rerun after `resume`
  and does not end as `SameInput`.
- For Build: `sched.rs` logs "waits for the plan window" for every held run;
  it should print the wait's own text.
