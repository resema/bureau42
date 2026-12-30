# Handoff: Build of story `rules` (#179)

## State

- `crates/b42-auto/src/rules.rs` has `holds`, `protected_files` and
  `data_loss_files`; no `todo!()` is left. No test file changed.
- The globs are constant lists, matched without regard to case and otherwise as
  `ask` is matched: `*` also crosses `/`.
- A new migration passes only if the file can be split into statements and each
  is `create table` with a column list, `create [unique] index`, or
  `alter table` whose every clause adds a nullable or defaulted column.
  Comments, strings, quoted names and dollar quotes are skipped as Postgres
  reads them. Anything else, or an unclosed quote, comment or parenthesis,
  counts as high risk.
- The tests of `b42-auto` and of the crates that depend on it passed: 1088 of
  1088. `cargo clippy -p b42-auto` reports only two unused dependencies in its
  manifest, which this story did not touch.
- Nothing calls `holds` yet.

## Assumptions

- ASSUMPTION: the data-loss file list and the ADR and StR files apply in every
  repository; only the SYS-94 files are limited to bureau42's own.
- ASSUMPTION: an open question is judged by its file alone, so a cut or
  unreadable change list does not hold it.
- ASSUMPTION: `create table ... as`, `partition of`, `of <type>`, and temporary
  or unlogged tables do more than create a table, so they wait.
- ASSUMPTION: the expression of a default is not judged. A new column whose
  default calls a function passes, although Postgres runs it on existing rows.
- ASSUMPTION: any added file under `crates/*/migrations/` is read as SQL, so a
  non-SQL file there waits.

## Owner answers

The answers of 2026-12-27 as `feature.md` records them: ADR and stakeholder
requirement changes wait; a high risk of losing data waits.

## Next

- The caller passes a rename with its old path in `previous`, the content at
  the head in `content`, and `complete: false` for a cut list.
- For a question the caller passes the repository-relative path of its file.
- The deciding agent still has to rate what the fixed rules cannot see, such
  as a default that calls a function which changes data.
