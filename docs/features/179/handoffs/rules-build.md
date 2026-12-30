# Handoff: Build of story `rules` (#179)

## State

- The owner sent the pull request back on 2026-12-30. Only part of that request
  could be done in this step, and **CI is red** on this commit.
- Done: `PROTECTED_FILES` in `crates/b42-auto/src/rules.rs` now holds every
  glob of `ask` in `bureau42.toml`, as a constant list. Auto mode leaves a
  protected-path merge of any of them to the owner, its own rules included.
- Not done: the new test and the change to SYS-94. This step may touch neither
  test files nor `docs/requirements/system.md`.
- Tests of `b42-auto` and the crates that depend on it: 1132 of 1134 passed.
  Two tests in `crates/b42-auto/tests/rules.rs` fail, because they require the
  behaviour from before the owner's decision:
  - `f179_a_protected_path_merge_of_other_files_in_the_own_repository_is_not_held`
    expects `b42-queue`, `b42-auto`, `trusted.rs` and `launch.rs` to pass.
  - `f179_the_rule_lists_differ_from_ask_only_as_intended` expects the globs in
    its `ONLY_IN_ASK` to be missing from the rules.
- The first is in this story's list of tests that should pass, and so is the
  second.
- Nothing calls `holds` yet.

## Assumptions

- ASSUMPTION: the owner's decision of 2026-12-30 wins over the two older tests
  and the story's spec where they disagree.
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

Inbox item 431:

```text
Question:
With every `ask` glob protected, auto mode approves no protected-path merge that touches one. May the two scenarios of `feature.md` that approve a `crates/b42-queue/**` change be changed to expect that it waits for you?

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): yes. Every protected-path merge that touches an ask glob, crates/b42-queue/** included, waits for the owner. Change both scenarios of feature.md.
```

## Next

Changes still needed, by a step that may touch these files:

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
3. In `docs/features/179/feature.md`: the "Protected paths" list is now too
   short. Two acceptance scenarios, "a bug fixes itself over a protected path"
   and "review and undo", have auto mode approve a change of
   `crates/b42-queue/**`. That can no longer happen.

- QUESTION: With every `ask` glob protected, auto mode approves no
  protected-path merge that touches one. May the two scenarios of `feature.md`
  that approve a `crates/b42-queue/**` change be changed to expect that it
  waits for you?
