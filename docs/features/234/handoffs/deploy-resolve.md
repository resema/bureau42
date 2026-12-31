# Handoff 234/deploy: Resolve

## State

- `origin/main` (304c199) is merged into `story/234/deploy` without
  conflicts. No code or test was changed in this step.
- **The branch is not ready to merge.** Expect the CI `test` check to fail.
- Tests of `b42-store`, `b42` and the crates that depend on them: 1892 run,
  1889 passed, 3 failed, 4 skipped.
- Two failures are this story's tests in `crates/b42/tests/deploy.rs`:
  - `sys170_a_deploy_and_a_rollback_with_a_restore_keep_the_pause`
  - `sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold`
- Both stop at the rehearsal's `start new`: the fake new build never sends a
  heartbeat, so the deploy ends `Failed` before the switch. The fix is in the
  tests, which this step may not change.
- The third, `b42-acceptance::f149 the_owners_order_not_the_issue_number`,
  found no `b42d` ready within 20 s in the full run. Run again with the rest
  of `f149`, all 9 passed.
- The Test step and Build that Inbox item 561 approved have no commit on this
  branch.
- So the answers to items 515 and 516 are not in the code. When the pause
  copy fails again in a later run, `restore_live` still gives the restored
  database the live name without writing a new pause. The old build can then
  work although the owner paused.
- `markdown`: the headings in this feature's handoffs have their blank line.

## Assumptions

- ASSUMPTION: the two `deploy.rs` tests also fail in CI. Here they ran with
  the test file's own `docker` stand-in, not with real Docker.
- ASSUMPTION: the `f149` failure is a timeout under load, not an effect of
  this story.
- ASSUMPTION: the owner's note on this run is about the `markdown` check only,
  and does not ask this step to build the answer to item 515.
- ASSUMPTION: `markdownlint-cli2` would pass. It is not available here, so it
  was not run.

## Owner answers

The note on this run:

```text
Kimi 3 on the owner's behalf: fixed the MD022 by hand on story/234/deploy as
653d950 (blank line after '## Owner answers' in
docs/features/234/handoffs/deploy-resolve.md:36); markdownlint-cli2 reports 0
issues. Re-queued #348 as queue entry 269. Not dropped: the demo story depends
on it.
```

Read, but not acted on in this step:

- Inbox item 515: finish the rollback in the first run, and write a new open
  pause into the restored database when the copy fails.
- Inbox item 516: a notice alone is not enough. The answer to 515 covers it.
- Inbox item 561: back to a Test step, then Build.

Inbox item 611:

```text
Question:
Will the Test step and Build approved in Inbox item 561 run before #348 is queued again? Without them two tests stay red, and the behaviour rejected in item 516 stays in the code.

Answer:
Claude on the owner's behalf: no, they will not run by themselves. The story lane has no route from a Resolve question back to Test or Build (crates/b42-feature/src/story.rs: queued with no entry and no input enqueues again; only a queue SentBack goes to Building). A hand reset to ready is not an option either: Test replaces the branch from main and would drop Build's work. So #348 is queued again, CI stays red on the two sys170 tests, the queue fails, and with resolves=1 the story becomes an exception; that exception will be sent back to Build with the 515/516/561 answers as input, including the approved test change (rehearsal heartbeat; failed-copy test and spec line). The missing route is filed as a bug.
```

## Next

- QUESTION: Will the Test step and Build approved in Inbox item 561 run before
  #348 is queued again? Without them two tests stay red, and the behaviour
  rejected in item 516 stays in the code.
- For the Test step, as item 561 says: make the two fake new builds beat in
  the rehearsal, and change the failed-copy test and its spec line to the
  answer to item 515.
- For Build: write that pause in `restore_live`.
- A change that made all `sys170` tests in `deploy.rs` pass when an earlier
  Resolve tried it, put before the first `psql` call of each new build's
  script:

```sh
case "$B42_HOME" in */rehearsal)
  while :; do
    psql -qc "insert into daemon_heartbeat (id, at, sha) values (1, now(), \
'$(basename "$(cd "$(dirname "$0")" && pwd -P)")') \
on conflict (id) do update set at = now(), sha = excluded.sha"
    sleep 0.3
  done ;;
esac
```
