# Handoff 234/deploy: Resolve

## State

- `origin/main` is merged into `story/234/deploy` without conflicts. No code
  or test was changed in this step.
- **The branch is not ready to merge.** Two things are still red, and both
  need a change this step may not make.
- Tests of `b42-store`, `b42` and the crates that depend on `b42-store`:
  1773 run, 1771 passed, 2 failed, 4 skipped. The two failures, in
  `crates/b42/tests/deploy.rs`:
  - `sys170_a_deploy_and_a_rollback_with_a_restore_keep_the_pause`
  - `sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold`
- Both fail the same way on e53e338, the commit before this merge. The fake
  new build never beats, so the rehearsal rejects it at `start new`. The
  deploy ends `Failed` before the switch, and no rollback happens.
- Tried in a throwaway worktree, since removed: in both tests, the new
  build's script beats when `B42_HOME` ends in `/rehearsal`. All three
  `sys170` tests in `deploy.rs` then pass.
- The `markdown` check: the likely cause is `deploy-build.md`, lines 48 and
  49, where no blank line follows `## Owner answers` (MD022, MD032). That
  file is outside the story paths, so it is unchanged.
- The answers to Inbox items 515 and 516 are not in the code. `restore_live`
  still fails the first run on a failed copy, and a later run finishes without
  writing a new pause.

## Assumptions

- ASSUMPTION: the `markdown` cause is as said above. It was found by reading;
  `markdownlint-cli2` is not available here, so it was not run.
- ASSUMPTION: the Docker stand-in built into `deploy.rs` behaves like the test
  container. There is no Docker here.
- ASSUMPTION: "do not change a test" also holds for this story's own tests
  when the merge had no conflict in them.

## Owner answers

Read, but not acted on in this step:

- Inbox item 515: finish the rollback in the first run, and write a new open
  pause into the restored database when the copy fails.
- Inbox item 516: a notice alone is not enough. The answer to 515 covers it.

Inbox item 560:

```text
Question:
Will you add the blank line after `## Owner answers` in `docs/features/234/handoffs/deploy-build.md` by hand, or allow a step to?

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): done by hand: 8375c2e on story/234/deploy fixes MD022/MD032 in deploy-build.md; markdownlint over the repository clean.
```

Inbox item 561:

```text
Question:
Can this story go back to a Test step, then Build? Test has to make the two fake builds beat in the rehearsal, and change the failed-copy test and the spec line as the answer to 515 says. Build then has to write the pause that 515 asks for.

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): yes: back to a Test step, then Build. Test: make the two fake new builds beat in the rehearsal (B42_HOME ending in /rehearsal, as tried), and change sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold and its spec line to the answer to 515 (a failed copy ends with a live database that is paused; a failed copy and a failed pause write keep the hold). Build: write that pause in restore_live.
```

## Next

- QUESTION: Will you add the blank line after `## Owner answers` in
  `docs/features/234/handoffs/deploy-build.md` by hand, or allow a step to?
- QUESTION: Can this story go back to a Test step, then Build? Test has to
  make the two fake builds beat in the rehearsal, and change the failed-copy
  test and the spec line as the answer to 515 says. Build then has to write
  the pause that 515 asks for.
- The change tried for the two tests, put before the first `psql` call of each
  new build's script:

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
