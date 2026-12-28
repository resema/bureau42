# Handoff: reproduce #210

## State

- **This checkout does not hold the reviewed code.** `main` is at `00322d9`
  (merge of PR #180, shallow clone). The review was of PR #207, head
  `28f765e`, which is not here. Fetching it needs credentials I lack.
- On this `main` I found no author, edit or fork check at all.
  `SECURITY.md` says bureau42 "will act only" on the owner's issues (#183).
- Four tests in `crates/b42-wire/tests/bug210.rs`, names `bug210_*`. All four
  fail on their assertions (`cargo nextest run -p b42-wire --test bug210`):
  - an issue without `user` is still taken;
  - an issue without `node_id` is still taken;
  - an answer is committed although `head.repo` is `null`;
  - a decision PR on page 2 of the open PRs is never read.
- The last two show defects of this `main`. The first two also fail only
  because no check exists here, so they do not prove the fail-open branches
  of #207.
- `cargo fmt --check` and clippy on the new test pass. I did not run the whole
  workspace test command.
- No product code changed.

Not covered by a test:

- Title edits by others (item 2): the test needs the shape of the edits query,
  which is in #207.
- The fork check of the queue (`crates/b42-queue/src/gh.rs`, item 1): `PrInfo`
  here has no field for the head repository, and #207's form of it is unknown.
- A failing edits query (item 4): same reason as item 2.

## Assumptions

- ASSUMPTION: "the owner" of `o/r` is the user with login `o`, and GitHub
  marks their issues `author_association: OWNER`.
- ASSUMPTION: an issue that is not the owner's is left out of `open_bugs`
  without an error.
- ASSUMPTION: a decision PR whose `head.repo` is `null` gets no commit. The
  test does not say whether `pass` reports an error.
- ASSUMPTION: the decision sync reads further pages as `&page=N`, as the
  other paged reads here do. A fix that uses `Link` headers or
  `gh --paginate` needs the fake routes of the page test changed.

## Owner answers

none

## Next

- The owner or the next step should first get PR #207 into the branch (merged,
  or the fix based on its head). A fix written on this `main` would build the
  checks of #183 a second time.
- After that, run `bug210_*` again. Watch `..._without_a_user_...`: its issue
  has a `node_id`, and the fake answers no edits query. If #207 drops an issue
  when that query fails, the test passes although the author check is still
  open. Then add an answer for the query to the test.
- Then add the tests for title edits, the queue fork check and a failing edits
  query against #207's interfaces.
- Existing tests give issues and PRs without `user`, `node_id` or `head.repo`
  (`sys1_open_bugs_*` in `forge.rs`, the fakes in `decisions.rs`). A fix that
  fails closed has to add these fields to them.
