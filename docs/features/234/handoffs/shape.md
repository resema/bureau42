# Handoff: Shape #234

## State

- Wrote `docs/features/234/feature.md` (vision, assumptions, four demo
  scenarios).
- Added StR-101, StR-102 and SYS-170 to SYS-176.
- Reused SYS-12, SYS-28 and SYS-64.
- Read the issue, SYS-64, the requirements, and parts of the hold, runner, merge
  queue, story scheduler, deploy, stuck, status and board code. No code, test or
  ADR changed. Nothing was run or tested.
- Today the deploy hold is one row in `deploy_hold`
  (`crates/b42-store/src/hold.rs`). Setting a hold overwrites that row, and
  lifting one deletes it, whoever wrote it.
- Today a deploy's rollback restores the database backup when a migration ran
  (`restore_live`, `crates/b42/src/deploy.rs`).

## Assumptions

- ASSUMPTION: runs and queue entries in flight finish; every new agent run is
  held, also one started by hand; work without an agent run goes on.
- ASSUMPTION: one pause for all repositories, with no end time.
- ASSUMPTION: a deploy may run during a pause, and a rollback keeps the pause
  as it is at that moment.
- ASSUMPTION: the Inbox shows the pause as a line, not as an item.
- ASSUMPTION: the board's key is `p`, with a confirmation.
- ASSUMPTION: a queue entry held by the pause is not reported as stuck.

The full list is in `feature.md`.

## Owner answers

none

## Next

For the owner:

- If bureau42 is still stopped by the hand-written `deploy_hold` row, a deploy
  (the one of this feature included) overwrites and then deletes that row. The
  lane would start again.
- To check at T1: a deploy is still possible during a pause, and the Inbox gets
  a line, not an item.

For Design and Cut:

- A held run can reuse the path of `RunnerError::Held`, which the lanes treat as
  a wait (`crates/b42-wire/src/agent.rs`), with its own reason text.
- The hold is read in three places besides the deploy offer: the runner, the
  queue's `claim` and the story scheduler's `take`. The pause should be judged
  under the same lock (`hold::lock`), or a start can race it.
- The pause is live state (SYS-12), so it needs a migration (an `ask` path).
- `restore_live` replaces the whole database. The pause has to survive that, or
  be kept outside what is restored (SYS-174).
- The board's `p` was checked only in `App::key` (`model.rs`), which ignores
  letters today.
