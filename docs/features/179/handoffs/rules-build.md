# Handoff: Build of story `rules` (#179)

## State

- The rules are built in `crates/b42-auto/src/rules.rs`. This attempt changed
  no code and no test, only this handoff. No `todo!()` is left in the file.
- `PROTECTED_FILES` holds every glob of `ask` in `bureau42.toml`.
- The two out-of-date tests were changed on the branch by hand (inbox item
  441). The CI output given to this step shows their failures before that.
- Run in this attempt: `b42-auto` and the crates that depend on it, 1134 of
  1134 tests passed.
- SYS-94 in `docs/requirements/system.md` and two scenarios of `feature.md`
  still describe the old behaviour. Both are outside this story's paths.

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

## Owner answers

- The owner's note to this step: "Claude on the owner's behalf: the two tests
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

## Next

These changes are already decided but not made. They need a step or person that
may touch the files:

- In `docs/requirements/system.md`, SYS-94: replace the list of paths after
  "names, without regard to case, no" with "path that matches a glob of `ask`
  in bureau42's `bureau42.toml`".
- In `docs/features/179/feature.md`: change the scenarios "a bug fixes itself
  over a protected path" and "review and undo" to expect that a
  `crates/b42-queue/**` change waits for the owner (inbox item 431), and update
  the "Protected paths" list.
