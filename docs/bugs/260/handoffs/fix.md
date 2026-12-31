# Fix #260: issue edits after intake reach bureau42

## State

- Intake (`crates/b42-feature/src/intake.rs`) now looks at known issues too.
  A feature in `idea` takes over an edited title and body.
- A later feature keeps its text and gets one Inbox item (`exception`, option
  `ok`) per edited text, holding the new title and body. `accepted` and
  `dropped` features get none.
- A title renamed by another account is not taken over. A new
  `FeatureForge::title_by_owner` asks GitHub who renamed it last. Body edits by
  others are still dropped by the #183 check.
- Shape (`shape.rs`): when the text changes while the step runs, the feature
  stays `idea` and Shape runs again on the new text. The first run has already
  pushed its draft and opened the pull request; the rerun adds to it.
- SYS-16 in `docs/requirements/system.md` says both behaviours.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1279
  tests run, all passed, 3 skipped.
- `cargo fmt --all` was run and
  `cargo clippy --workspace --all-targets -- -D warnings` passes.
- The Inbox item and the rerun of Shape were checked with a temporary test,
  which I removed because this step may not change test files. No committed
  test covers them. The rename answer has a unit test in `github.rs`.
- The rename query has never run against real GitHub.

## Assumptions

- ASSUMPTION: "not yet shaped" means state `idea`, or an `exception` raised in
  `idea`.
- ASSUMPTION: after that an edit raises an Inbox item and changes nothing, as
  the issue proposes. This holds until the feature is `accepted` or `dropped`.
- ASSUMPTION: only the latest rename counts: a title the owner renamed last is
  the owner's.
- ASSUMPTION: GitHub's GraphQL schema has `RenamedTitleEvent` with `actor`, as
  the query expects. If the query fails, intake of that repository fails for
  that pass and logs it.

## Owner answers

none

## Next

- QUESTION: After a feature is shaped, is an Inbox item that leaves the feature
  unchanged what you want for your edit of its issue?
- On the first pass after deployment, each shaped feature whose issue already
  differs from its stored text raises one item.
- Answering `ok` only closes the item. To apply an edit, give it as the note of
  a `send back`; the stored title and body stay old.
- A very short window remains: an edit taken in between Shape's last check and
  the save of `shaped` raises no item.
- Try a rename from a second account on a real issue before the repository
  goes public.
