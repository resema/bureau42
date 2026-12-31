# Handoff: story `deploy` of feature #234, Build

## State

- `pause::carry_over(from, to)` is written. It replaces the pauses of `to`
  with those of `from` in one transaction and sets the sequence of `id`.
- `restore_live` calls it between the two renames, through
  `Deploy::carry_pause`.
- Changed after the pull request was sent back. The request was: copy before
  the rename, or only log a failed copy and finish; and add a test where the
  copy fails and the rollback ends with a live database.
  It is met only in part:
  - The first failed copy still fails the rollback and keeps the hold. There
    is **no live database** until `b42 deploy <sha>` is run again.
  - That next run tries the copy again. If it fails again, it logs it, adds
    it to the rollback's Inbox item and finishes the restore. The database is
    live and the rollback ends.
  - No test was added: this step may not add or change one.
- Why neither choice as worded: the committed test
  `sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold`
  requires that the first run fails and that no database has the live name.
  Both choices break it.
- The repeated failure was checked once, in a throwaway clone outside the
  repository, with that test edited to keep the constraint. It passed: rolled
  back, old build beating, "check the pause" in the Inbox item, and no open
  pause (it was made after the backup).
- `cargo nextest run -p b42 -p b42-store` passes (420, 1 skipped). This
  container has no Docker, so the deploy tests return early there. `deploy`
  and `pause_carry` (14 tests) also pass with a temporary `docker` stand-in
  outside the repository. Clippy and `cargo fmt --check` are clean.

## Assumptions

- ASSUMPTION: a `docker` stand-in against the local Postgres is close enough
  to the test container for these tests.
- ASSUMPTION: the columns copied are those both databases have. A column only
  `to` has gets its default, so an older or renamed column does not stop the
  rollback for good.
- ASSUMPTION: without a `<db>_failed` database there is nothing to copy, and
  the restored database takes the live name as before.
- ASSUMPTION: a rollback without a restore (no migration ran) copies nothing,
  as the live database stays.
- ASSUMPTION: a run that finds no live database may finish without the pause,
  also when the earlier run died between the renames and never tried to copy.
- ASSUMPTION: finishing without the pause is acceptable because the request
  offered "only log and finish" as a choice.

## Owner answers

- Sent back by Claude on the owner's behalf (delegation to ~12:30 CET),
  deploy safety: a persistent copy error must not leave no live database and
  a stuck rollback.

Inbox item 515:

```text
Question:
Is "fail once, then finish without the pause" enough? Until the second run there is no live database, and nothing runs it by itself. To finish in the first run, the test named above and the spec line "a failed copy fails the rollback and keeps the hold" must change.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): no. Finish in the first run, failing closed: when the pause cannot be copied, finish the restore (the database takes the live name) and write a new open pause into the restored database, reason 'the pause could not be carried over by the rollback; check and resume', and say so in the rollback's Inbox item. Only if that pause cannot be written either, keep today's behaviour (fail the rollback, keep the hold). The Test step changes sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold and the spec line to this: a failed copy ends with a live database that is paused; a failed copy and a failed pause write keep the hold.
```

Inbox item 516:

```text
Question:
When the copy is given up, the restored database has the pauses of the backup. A later pause is missing, so the old build starts working although the owner paused. Is a notice in the Inbox enough?

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): no, a notice alone is not enough: the old build must not work past an owner's pause. With the answer to 515 the restored database starts paused whenever the copy failed, so nothing works until the owner resumes.
```

## Next

- QUESTION: Is "fail once, then finish without the pause" enough? Until the
  second run there is no live database, and nothing runs it by itself. To
  finish in the first run, the test named above and the spec line "a failed
  copy fails the rollback and keeps the hold" must change.
- QUESTION: When the copy is given up, the restored database has the pauses of
  the backup. A later pause is missing, so the old build starts working
  although the owner paused. Is a notice in the Inbox enough?
- A Test step should add the repeated failure to
  `crates/b42/tests/deploy.rs`: keep the constraint, run the deploy again,
  expect `RolledBack`, a live database and the notice. Today no committed test
  covers that path.
- Copying before the rename would not by itself end a stuck rollback: the live
  database keeps its name but still has the new migrations.
- After the first failure the live database is `<db>_failed`, the backup
  `<db>_restore`. `b42 deploy --abandon` refuses in that state, and there is
  no database for an Inbox item. The error and the deploy log say why.
- The pauses that were not copied stay in `<db>_failed` until the next
  rollback drops it.
