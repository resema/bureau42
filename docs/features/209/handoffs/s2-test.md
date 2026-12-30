# Handoff: Test #209 s2

## State

- Ten tests in `crates/b42-gh/tests/issue.rs`, with stored answers in
  `crates/b42-gh/tests/fixtures/issue/`.
- Stubs: `crates/b42-gh/src/issue.rs` (new; `Part`, `Change`, `Issue`, `read`
  with `todo!()`) and `crates/b42-gh/src/lib.rs` (`pub mod issue;`).
- `cargo nextest run -p b42-gh --profile ci`: the ten new tests fail on the
  `todo!()`, the other nine pass. The whole workspace was not run.

## Assumptions

- ASSUMPTION: the interface is `issue::read(&Gh, "owner/name", i32)`, async,
  returning `anyhow::Result<Issue>`. No design doc names it.
- ASSUMPTION: times stay the strings GitHub gives; they compare as text.
- ASSUMPTION: the one answer is GraphQL `repository.issueOrPullRequest`. The
  fixtures were written by hand, not taken from real GitHub.
- ASSUMPTION: "history not complete" is `pageInfo.hasNextPage` of either
  `userContentEdits` or the rename `timelineItems`, both read with `first:`.
- ASSUMPTION: `open` is true only for the state `OPEN`; `MERGED` is not open.
- ASSUMPTION: `author` is `None` when GitHub gives no author.
- ASSUMPTION: the order of `changes` and of the two kinds in it is free.
- ASSUMPTION: real GitHub may list the first version of a body as an entry of
  `userContentEdits`. No test says whether the reader keeps or drops it, and no
  fixture holds one.

## Owner answers

none

## Next

- The query must fit the fixtures, with no aliases: `__typename`, `title`,
  `body`, `state`, `createdAt`, `author { login }`,
  `labels { pageInfo nodes { name } }`,
  `userContentEdits(first:) { pageInfo { hasNextPage } nodes { editedAt
  editor { login } } }` and
  `timelineItems(itemTypes: [RENAMED_TITLE_EVENT], first:)` with `createdAt`
  and `actor { login }` of each `RenamedTitleEvent`.
- `issueOrPullRequest` needs the fields on both `Issue` and `PullRequest`.
- `Gh::api` sends every field with `-f`, as a string. An `Int!` variable for
  the number needs `-F`, or put the number into the query.
- The error of a failed call must keep what `gh` printed (`GhError` does).
- Compare the fixtures with one real `gh api graphql` answer before trusting
  them, above all the first entry of `userContentEdits`.
