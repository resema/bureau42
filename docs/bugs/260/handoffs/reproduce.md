# Reproduce #260: issue edits after intake never reach bureau42

## State

- Added one failing test to `crates/b42-feature/tests/intake.rs`:
  `bug260_an_edit_of_an_idea_issue_updates_title_and_body`. No other code
  changed.
- It runs intake, edits the issue's title and body, and runs intake again.
  The feature is still an `idea` with `Old title` and `old body`; expected
  `New title` and `new body`.
- The test has its own `EditableForge`, because `FakeForge`
  (`crates/b42-feature/src/fakes.rs`) cannot edit an issue and is outside the
  test paths.
- `b42-postgres`, then
  `cargo nextest run --workspace --profile ci --no-fail-fast`: 1278 tests run,
  1277 passed, this one failed, 3 skipped.
- `cargo fmt --all -- --check` passes.
- Not tested: an edit after the feature is shaped (no Inbox item is raised
  today, and `intake` has no Inbox to raise one with), and edits by other
  accounts.

## Assumptions

- ASSUMPTION: "not yet shaped" means the feature's state is `idea`.
- ASSUMPTION: an update is not counted as new, so `intake` still returns 0 for
  an edited issue.
- ASSUMPTION: the fix keeps `open_features` as the way intake sees edits. The
  test edits what that call returns and needs no new method on `FeatureForge`.

## Owner answers

none

## Next

- QUESTION: After a feature is shaped, should an owner's edit of its issue
  raise an Inbox item and leave the feature unchanged? The issue marks this as
  an ASSUMPTION. Once confirmed it needs its own test.
- QUESTION: Should a title renamed by another account be ignored too? The #183
  fix checks only body edits (its ASSUMPTION), so a fix that copies the title
  on every pass would take over a collaborator's rename.
- A body edited by another account already drops the issue from
  `open_features` (`docs/bugs/183/handoffs/fix.md`), so intake does not see it.
- SYS-16 records an issue once. The fix should keep one feature per issue and
  may need the requirement's wording extended.
- The fix should check whether a shape step already running for an `idea` can
  still use the old text. This was not looked at here.
