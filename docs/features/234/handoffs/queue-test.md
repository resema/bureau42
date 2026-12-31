# Handoff: Test of story `queue`, feature #234

## State

- New file `crates/b42-queue/tests/pause.rs` with five tests. No stubs, no
  production code, no existing test changed.
- All five fail today: the queue merges although a pause is open.
  - `a_queued_entry_stays_queued_while_paused`
  - `an_entry_in_flight_finishes_with_its_merge_and_the_next_stays_queued`
  - `an_entry_that_recovery_puts_back_to_queued_waits`
  - `after_resume_the_waiting_entry_is_merged`
  - `a_pause_written_under_the_lock_of_new_work_holds_the_claim`
- Ran `cargo nextest run -p b42-queue --test pause`. The other tests of the
  crate were not run here; only a test file was added.

## Assumptions

- ASSUMPTION: a held claim ends the run as under a deploy hold: the report
  counts nothing, and a held entry causes no forge call of its own.
- ASSUMPTION: recovery still runs while paused and requeues in-flight entries
  with the detail `requeued after restart`.
- ASSUMPTION: "in flight" starts with `updating`, so a pause set during the
  branch update lets that entry pass its checks and merge.
- ASSUMPTION: the demo scenarios of the feature are covered here only for the
  queue's part; steps, deploy, board, status line and Inbox belong to other
  stories.

## Owner answers

none

## Next

- Make `claim` in `crates/b42-queue/src/engine.rs` return false while
  `b42_store::pause::current` gives a pause. Ask it inside the claim's
  transaction, after `b42_store::hold::lock`: the last test writes the pause
  in a transaction that holds this lock while the run waits for it.
- `b42_store::pause` already exists on the default branch.
