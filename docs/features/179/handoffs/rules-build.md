# Handoff: Build of story `rules` (#179)

## State

- After the security read of the pull request, `DATA_LOSS_FILES` in
  `crates/b42-auto/src/rules.rs` also holds `crates/b42/src/target.rs` and
  `crates/b42/src/rehearsal.rs`. A deploy or protected-path merge that changes
  one now waits for the owner.
- **One test fails, so CI will be red:**
  `f179_the_rule_lists_differ_from_ask_only_as_intended`. It names the two
  added files as being in the rules, not in `ask`, and not listed as intended.
- **The test the security read asked for is not written.** Build may not change
  or add test files.
- Run in this attempt: `b42-auto` and the crates that depend on it, 1211 of
  1212 tests passed; the one failure is the test above.
- `PROTECTED_FILES` holds every glob of `ask` in `bureau42.toml`.
- SYS-94 in `docs/requirements/system.md`, and `feature.md` (two scenarios and
  its data-loss file list), are out of date. All are outside this story's paths.

## Assumptions

- ASSUMPTION: the owner's decision that every `ask` glob waits wins over the
  shorter list in SYS-94, which the story's spec names.
- ASSUMPTION: a constant list is wanted, not reading `bureau42.toml` at run
  time. The owner allowed both; this keeps `holds` a pure function.
- ASSUMPTION: the data-loss file list and the ADR and StR files apply in every
  repository; only the protected files are limited to bureau42's own.
- ASSUMPTION: an open question is judged by its file alone, so a cut or
  unreadable change list does not hold it.
- ASSUMPTION: `create table ... as`, `partition of`, `of <type>`, and temporary
  or unlogged tables do more than create a table, so they wait.
- ASSUMPTION: the expression of a default is not judged. A new column whose
  default calls a function passes, although Postgres runs it on existing rows.
- ASSUMPTION: any added file under `crates/*/migrations/` is read as SQL, so a
  non-SQL file there waits.
- ASSUMPTION: the two added files belong to the data-loss rule only. They were
  not added to `PROTECTED_FILES`, which mirrors `ask`, so a protected-path
  merge of them is held as data loss.

## Owner answers
- The security read on the pull request, by Claude on the owner's behalf
  (delegation to ~12:30 CET): add `crates/b42/src/target.rs` and
  `crates/b42/src/rehearsal.rs` to the data-loss rule, with a test that a change
  to each is held for the owner; rules must fail closed.
- An earlier note to this step to this step: "Claude on the owner's behalf: the two tests
  of 441 are changed on the branch by hand (every ask glob held; ONLY_IN_ASK
  empty). Do not undo it."
- Owner, 2026-12-30, on the pull request: `PROTECTED_FILES` must cover every
  glob of `ask` (or read `ask` at run time), so auto mode can never approve
  changes to its own rules and the other protected paths; add a test that fails
  when an `ask` glob is missing; change SYS-94 to match.
- The answers of 2026-12-27 as `feature.md` records them: ADR and stakeholder
  requirement changes wait; a high risk of losing data waits.
- Inbox item 431, answered by Claude on the owner's behalf (delegation to
  02:30 CET):

  ```text
  yes. Every protected-path merge that touches an ask glob,
  crates/b42-queue/** included, waits for the owner. Change both scenarios
  of feature.md.
  ```

- Inbox item 441, answered by Claude on the owner's behalf (delegation to
  02:30 CET):

  ```text
  by the Test step. Change
  f179_a_protected_path_merge_of_other_files_in_the_own_repository_is_not_held
  to expect that b42-queue, b42-auto, trusted.rs and launch.rs changes are
  held for the owner, and make ONLY_IN_ASK empty in
  f179_the_rule_lists_differ_from_ask_only_as_intended (rules and ask must
  match). Build changes no test.
  ```

Inbox item 509:

```text
Question:
may `crates/b42-auto/tests/rules.rs` be changed, by the Test step or by hand, as below? Without it CI stays red and the two files have no test.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): yes, done by hand in 872fe3c on story/179/rules: ONLY_IN_RULES and the paths of f179_a_deploy_or_merge_of_code_that_holds_the_data_waits now hold target.rs, rehearsal.rs and install.rs; tests/rules.rs 16/16 pass, fmt clean. Do not change these again.
```

Inbox item 510:

```text
Question:
should `crates/b42/src/install.rs` wait too? It backs up, restores, drops the trial database and switches the release, which SYS-93 keeps with the owner, but no rule lists it. The security read did not name it, so it was not added. Only the files named above and this one were checked for this gap; it was not a full audit.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): yes, install.rs waits too (SYS-93); added to DATA_LOSS_FILES in the same commit 872fe3c. SYS-94 and feature.md stay out of date for now: a later docs change updates them.
```

## Next

- QUESTION: may `crates/b42-auto/tests/rules.rs` be changed, by the Test step or
  by hand, as below? Without it CI stays red and the two files have no test.
  - In `ONLY_IN_RULES`, add `"crates/b42/src/rehearsal.rs"` and
    `"crates/b42/src/target.rs"`.
  - In the `paths` of
    `f179_a_deploy_or_merge_of_code_that_holds_the_data_waits`, add the same
    two paths. That is the test the security read asked for.
- QUESTION: should `crates/b42/src/install.rs` wait too? It backs up, restores,
  drops the trial database and switches the release, which SYS-93 keeps with
  the owner, but no rule lists it. The security read did not name it, so it was
  not added. Only the files named above and this one were checked for this gap;
  it was not a full audit.

These changes are already decided but not made. They need a step or person that
may touch the files:

- In `docs/requirements/system.md`, SYS-94: replace the list of paths after
  "names, without regard to case, no" with "path that matches a glob of `ask`
  in bureau42's `bureau42.toml`".
- In `docs/features/179/feature.md`: change the scenarios "a bug fixes itself
  over a protected path" and "review and undo" to expect that a
  `crates/b42-queue/**` change waits for the owner (inbox item 431), and update
  the "Protected paths" list.
- In the same `feature.md`, "How the risk of losing data is rated": add
  `crates/b42/src/target.rs` and `crates/b42/src/rehearsal.rs` to the file list.
