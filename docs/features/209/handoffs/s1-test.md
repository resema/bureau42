# Handoff: Test 209/s1

## State

- Tests written:
  - `crates/b42-bug/tests/adoption.rs`: 18 tests of the rule.
  - `crates/b42-store/tests/adoptions.rs`: 15 tests of the stored adoptions,
    the migration's mark and the "left alone" item.
  - `crates/b42-store/tests/schema.rs`:
    `sys12_migrations_create_all_tables` now expects `adoptions`.
- Stubs (bodies are `todo!()`):
  - `crates/b42-bug/src/adoption.rs`, new.
  - `crates/b42-bug/src/lib.rs`, one `pub mod` line.
  - `crates/b42-store/src/adoptions.rs`, new.
  - `crates/b42-store/src/lib.rs`, one `pub mod` line.
- No migration exists yet.
- Ran `b42-postgres`, then the workspace tests with `--no-fail-fast`:
  1355 run, 1321 passed, 34 failed, 4 skipped. The failures are the 33 new
  tests and the changed schema test. They stop at `todo!()`, at the missing
  `*_adoptions.sql` migration or at the missing table.
- PR #207 is on the default branch (`crates/b42-wire/src/github.rs`), so the
  item tests follow the spec's "use its mark and item" case.
- No test covers a scenario of the acceptance demo in `feature.md`: each
  needs intake (`s3`) or the command (`s4`).

## Assumptions

- ASSUMPTION: #207's item is the one item: kind `exception`, subject
  `issue #<n>`, title `Issue #<n> is left alone: <reason>`, option `ok`. A
  newly raised item has `ok` too. No `leave` option is required, and `ok`
  stands in for it.
- ASSUMPTION: #207's mark is the item itself, so the migration adds no table
  for the mark. The schema test lists only `adoptions` as new. A new column is
  possible.
- ASSUMPTION: forgetting may delete or change the old item. No test reads the
  old item after it is forgotten.
- ASSUMPTION: #207 can hold two open items for one issue (one per reason).
  Closing closes both with `adopted`.
- ASSUMPTION: the caller gives the item's title and body. The wording that
  names the options and `b42 adopt` (SYS-30) is for `s3` and not tested here.
- ASSUMPTION: the close takes the author as text, `owner` or `bureau42`, as
  `inbox_items.answered_by` of feature 179 stores it.
- ASSUMPTION: times are text in GitHub's form `YYYY-MM-DDTHH:MM:SSZ`, in the
  rule and in `Adoption.changed_at`. This needs no new dependency.
- ASSUMPTION: a change in the same second as `changed_at` is not "after" it,
  also when the owner made it. The text must then equal the stored one.
- ASSUMPTION: a change with no named editor made before the adoption does not
  count against it.
- ASSUMPTION: logins match in any case, as #207's check does.
- ASSUMPTION: the default branch as cloned already holds what features 188 and
  201 add to these files. This was not checked.

## Owner answers

none

## Next

- The interface the tests use:
  - `b42_store::adoptions`: `Adoption`, `save`, `read`, `raise_left_alone`,
    `close_left_alone`, `forget_left_alone`. All take `&mut PgConnection`.
  - `b42_bug::adoption`: `Change`, `IssueText`, `accepted`, and `Adoption`
    re-exported from the store.
- Table `adoptions`: `repo_id`, `issue_number`, `title`, `body`, `changed_at`
  and `adopted_at` (arc42 5). Both times are `timestamptz`.
- The migration file name must end in `_adoptions.sql`. The mark test finds it
  by that name and runs all earlier migrations first.
- `raise_left_alone` gives `None` if the owner was told, also under another
  title, and for items `github.rs` raised itself.
- Two passes at once must raise one item. #207 uses an advisory lock for this
  in `GitHub::left_alone`.
- `github.rs` is not a path of this story, so it keeps raising its own item
  until `s3`.
- QUESTION: the spec gives the item the options `leave` and `adopted`, and
  also says to use #207's item, whose one option is `ok`. The tests keep `ok`
  and add `adopted`. Should `ok` be replaced by `leave`?
