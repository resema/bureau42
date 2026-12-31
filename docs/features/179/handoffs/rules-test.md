# Handoff: Test of story `rules` (#179)

## State

- Tests are in `crates/b42-auto/tests/rules.rs`, 16 of them, all with the
  prefix `f179_`. They need no database.
- Stubs with `todo!()` are in `crates/b42-auto/src/rules.rs`: the types
  `Case`, `Change`, `ChangedFile`, `Changes`, `Rule` and the functions
  `holds`, `protected_files`, `data_loss_files`.
- `cargo nextest run -p b42-auto --profile ci`: the 16 new tests fail, each at
  a `todo!()`. The 10 tests of `switch.rs` pass.
- The crates that depend on `b42-auto` ran 1062 tests: 1061 passed. One,
  `b42-acceptance::f141 a_daemon_that_keeps_crashing`, failed with an index
  out of bounds at `f141.rs:247`. It passed when the 11 tests of `f141` were
  run again, so it looks flaky.

## Assumptions

- ASSUMPTION: the interface is
  `holds(case, own_repository, changes) -> BTreeSet<Rule>`; empty means no
  rule holds the item. `changes` is `None` when the list cannot be read.
- ASSUMPTION: the caller says whether the repository is bureau42's own. How it
  finds that out (`self_repo`) is not part of this story.
- ASSUMPTION: an open question carries its file in `Case::Question`; its
  changed files are an empty, complete list.
- ASSUMPTION: a cut or unreadable list hits every rule that reads files for
  the case: ADR and StR for `intent` and `cut`, data loss for a deploy, both
  and the protected files for a protected path.
- ASSUMPTION: a deploy is not held by an ADR or StR file, `intent` and `cut`
  are not held by the data-loss or protected files, and `retry` and
  `permission` are held by no file rule.
- ASSUMPTION: a protected path in another repository gives
  `Rule::OtherRepository`, apart from `Rule::ProtectedFile`.
- ASSUMPTION: an existing migration is one that is modified, removed or
  renamed; a new one is `Change::Added`, with its content at the head. No
  content means high risk.
- ASSUMPTION: "adds nullable or defaulted columns" excludes a `primary key`
  column without a default. A unique index counts as creating an index.
- ASSUMPTION: `protected_files()` spells the globs as SYS-94 does.
  `data_loss_files()` spells `{deploy,release,supervise}*` as the three globs
  that `ask` has, and leaves out migrations.
- ASSUMPTION: the intended differences from `ask` are listed in the test
  (`ONLY_IN_ASK`, `ONLY_IN_RULES`). A later change to `ask` alone has to be
  added there.

## Owner answers

The answers of 2026-12-27 as `feature.md` records them: ADR and stakeholder
requirement changes wait; a high risk of losing data waits.

## Next

- Fill in the three functions; constants behind the two list functions fit
  arc42 08 "constant lists".
- The SQL rule must skip `--` and `/* */` comments, ignore case, and judge
  every statement and every clause of an `alter table`.
- The list test compares glob strings, not what they match.
- `ONLY_IN_ASK` holds the merge queue, auto mode's own crate and the agent
  adapter, so auto mode may approve changes to them. Design and Cut already
  raised this; SYS-94 is unchanged.
