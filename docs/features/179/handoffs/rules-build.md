# Handoff: Build of story `rules` (#179)

## State

- `crates/b42-auto/src/rules.rs` is written; no stub is left.
- `DATA_LOSS_FILES` also holds `crates/b42/src/target.rs`, `rehearsal.rs` and
  `install.rs` of the same directory. A deploy or protected-path merge that
  changes one waits for the owner. The tests cover all three (872fe3c).
- `PROTECTED_FILES` holds every glob of `ask` in `bureau42.toml`.
- This attempt changed only this handoff, to fix the Markdown line length that
  failed CI and to drop what is no longer true.
- Run in this attempt: `cargo nextest run -p b42-auto --profile ci`, 48 of 48
  tests passed. Crates that depend on it were not run again, as no code changed.
  The Markdown linter was not run.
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
- ASSUMPTION: `target.rs`, `rehearsal.rs` and `install.rs` belong to the
  data-loss rule only. They are not in `PROTECTED_FILES`, which mirrors `ask`,
  so a protected-path merge of them is held as data loss.

## Owner answers

- The security read on the pull request, by Claude on the owner's behalf
  (delegation to ~12:30 CET): add `target.rs` and `rehearsal.rs` to the
  data-loss rule, with a test that a change to each is held for the owner; rules
  must fail closed.
- An earlier note to this step: "Claude on the owner's behalf: the two tests of
  441 are changed on the branch by hand (every ask glob held; ONLY_IN_ASK
  empty). Do not undo it."
- Owner, 2026-12-30, on the pull request: `PROTECTED_FILES` must cover every
  glob of `ask` (or read `ask` at run time), so auto mode can never approve
  changes to its own rules and the other protected paths; add a test that fails
  when an `ask` glob is missing; change SYS-94 to match.
- The answers of 2026-12-27 as `feature.md` records them: ADR and stakeholder
  requirement changes wait; a high risk of losing data waits.
- Inbox item 431, by Claude on the owner's behalf (delegation to 02:30 CET):
  every protected-path merge that touches an `ask` glob, `crates/b42-queue/**`
  included, waits for the owner; change both scenarios of `feature.md`.
- Inbox item 441, by Claude on the owner's behalf (delegation to 02:30 CET):
  the Test step changes the two out-of-date tests; Build changes no test.
- Inbox item 509, by Claude on the owner's behalf (delegation to ~12:30 CET):
  yes, the test change was done by hand in 872fe3c. Do not change these again.
- Inbox item 510, by Claude on the owner's behalf (delegation to ~12:30 CET):
  yes, `install.rs` waits too (SYS-93). SYS-94 and `feature.md` stay out of date
  for now; a later docs change updates them.

## Next

No open question. A later docs change (inbox item 510) has to make these edits:

- In `docs/requirements/system.md`, SYS-94: replace the list of paths after
  "names, without regard to case, no" with "path that matches a glob of `ask`
  in bureau42's `bureau42.toml`".
- In `docs/features/179/feature.md`: change the scenarios "a bug fixes itself
  over a protected path" and "review and undo" to expect that a
  `crates/b42-queue/**` change waits for the owner (inbox item 431), and update
  the "Protected paths" list.
- In the same `feature.md`, "How the risk of losing data is rated": add
  `crates/b42/src/target.rs`, `crates/b42/src/rehearsal.rs` and
  `crates/b42/src/install.rs` to the file list.
