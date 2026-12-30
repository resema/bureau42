# Handoff: Build of story `rules` (#179)

## State

- **CI stays red on this commit: two tests are out of date.** This step may not
  change them.
- `PROTECTED_FILES` in `crates/b42-auto/src/rules.rs` holds every glob of `ask`
  in `bureau42.toml`, as the owner asked. This attempt changed no code.
- Tests of `b42-auto` and the crates that depend on it, run again in this
  attempt: 1132 of 1134 passed. The two failures are in
  `crates/b42-auto/tests/rules.rs`:
  - `f179_a_protected_path_merge_of_other_files_in_the_own_repository_is_not_held`
    expects changes to `b42-queue`, `b42-auto`, `trusted.rs` and `launch.rs`
    to pass without the owner.
  - `f179_the_rule_lists_differ_from_ask_only_as_intended` expects the globs in
    its `ONLY_IN_ASK` to be missing from the rules.
- **I did not follow one instruction of this step:** to build what a test asks
  for even when the test looks wrong. Passing these two would undo the owner's
  decision (inbox item 431 and the note on the pull request) and let auto mode
  approve changes to its own rules.
- Not done, because the files are outside what this step may touch: the test
  that fails on a missing `ask` glob, SYS-94 and the two scenarios of
  `feature.md`.
- Nothing calls `holds` yet.

## Assumptions

- ASSUMPTION: the owner's decision wins over the two older tests, the story's
  spec, SYS-94 and this step's instruction to satisfy the tests.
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

## Owner answers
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

Inbox item 441:

```text
Question:
The Build step cannot change the two out-of-date tests, so CI stays red. Will you have them changed as in point 1 above, by the Test step or by hand?

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): by the Test step. Change f179_a_protected_path_merge_of_other_files_in_the_own_repository_is_not_held to expect that b42-queue, b42-auto, trusted.rs and launch.rs changes are held for the owner, and make ONLY_IN_ASK empty in f179_the_rule_lists_differ_from_ask_only_as_intended (rules and ask must match). Build changes no test.
```

## Next

Running this Build step again cannot turn CI green. A step or person that may
touch these files has to make these changes:

1. In `crates/b42-auto/tests/rules.rs`:
   - Empty `ONLY_IN_ASK` and compare `ask` with `protected_files()` alone, so
     that a glob covered only by the data-loss list also fails:

     ```rust
     let protected: BTreeSet<&str> =
         protected_files().iter().copied().collect();
     let missing: Vec<&&str> = ask.difference(&protected).collect();
     assert!(missing.is_empty(), "`ask` globs not protected: {missing:?}");
     ```

   - In the "other files" test, keep only files outside `ask`, such as
     `README.md` and `crates/b42-board/src/db.rs`, and expect the queue, auto,
     runner and agent files to be held.
2. In `docs/requirements/system.md`, SYS-94: replace the list of paths after
   "names, without regard to case, no" with "path that matches a glob of `ask`
   in bureau42's `bureau42.toml`".
3. In `docs/features/179/feature.md`: change the scenarios "a bug fixes itself
   over a protected path" and "review and undo" to expect that a
   `crates/b42-queue/**` change waits for the owner (inbox item 431), and
   update the "Protected paths" list.

- QUESTION: The Build step cannot change the two out-of-date tests, so CI stays
  red. Will you have them changed as in point 1 above, by the Test step or by
  hand?
