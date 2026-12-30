# Handoff: Build #209 s2

## State

- `issue::read` in `crates/b42-gh/src/issue.rs` is written. It makes one
  `gh api graphql` call and no mutation. `lib.rs` needed no further change.
- A failed call, GraphQL `errors`, a null issue, or a missing part of the
  answer (also a missing `hasNextPage`) is an error.
- `cargo nextest run --workspace --profile ci`: 1342 passed, 4 skipped.
  Clippy and `fmt --check` on `b42-gh` are clean.
- No call to real GitHub was made.

## Assumptions

- ASSUMPTION: `state` of an issue and of a pull request have different types,
  so GitHub may refuse one name for both. The query asks a pull request for
  `pullRequestState: state`. The reader takes that key, else `state`. The
  stored pull request answers use `state`, so no test covers the alias.
- ASSUMPTION: the query is valid for GitHub's schema. No test can tell, as the
  fake `gh` answers any query.
- ASSUMPTION: every entry of `userContentEdits` is a change. If GitHub lists
  the first version of an edited body there, it shows up as one body change,
  by the author, at the creation time.
- ASSUMPTION: an issue has at most 100 labels, so one page holds them all.
  `complete` speaks of body edits and renames only.

## Owner answers

none

## Next

- Before intake relies on this, run the query once against real GitHub, for an
  edited issue and for a pull request. That settles the first three
  assumptions. The stored answers were written by hand.
- `changes` is not sorted: body edits come first, then title renames.
- The error of a failed `gh` call repeats its arguments, so the whole query
  is in the message.
