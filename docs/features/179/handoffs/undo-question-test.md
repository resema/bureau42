# Feature 179 undo-question test handoff

## State

- Added 4 tests in `crates/b42-inbox/tests/reopen.rs` (opening a question again
  reads as before the answer) and 5 in `crates/b42-wire/tests/undo_question.rs`
  (keep and undo, each before and after the merge, with a fake `gh` and a
  local git remote).
- Added two compile-only stubs:
  - `crates/b42-inbox/src/decision.rs`: `reopen(doc, q_id, recommended)`.
  - `crates/b42-wire/src/decisions.rs`: `DecisionSync::with_git_base`.
- All 9 new tests fail: at a stub, or because no commit is made yet. The other
  227 tests of `b42-inbox` and `b42-wire` pass.
- `CARGO_HOME` was not writable here, so the runs used one under `/tmp`.

## Assumptions

- ASSUMPTION `DecisionSync::pass` carries keep and undo, so `b42d` needs no
  change. It finds them in `auto_decisions` (`item_case` `question`,
  `unmark_asked`) and `auto_undos`.
- ASSUMPTION `recommended` is the letter of the row that was bold before the
  answer, `None` without one. The spec's "no bold row" means the bold the
  answer added: a recommended row stays bold, as "reads as before" asks.
- ASSUMPTION A kept answer reads exactly as the owner's own would: `Owner's
  note (<day of the answer>): <note>`, and no line without a note.
- ASSUMPTION Git work goes to `<git_base>/<owner/name>.git`, by default
  GitHub. Branches are pushed with git and pull requests opened with
  `POST repos/<repo>/pulls`, as `LiveReverter` does.
- ASSUMPTION GitHub says whether the decision pull request is merged
  (`GET repos/<repo>/pulls/<n>`: `merged`, `merge_commit_sha`). The owner may
  have merged it by hand, so there may be no queue entry for it.
- ASSUMPTION After a merged revert the question is asked as ADR-0034 point 5
  says: the change is applied again on a fresh branch from the default branch,
  with the question open, in a new pull request labelled `decision`. Without an
  open pull request the owner's answer could not be committed. The branch name
  is free.
- ASSUMPTION Before the merge an undo ends as `done` once the document is
  opened again, and the question is a new Inbox item; the answered one stays.
- ASSUMPTION A `keep/<n>` or `undo/<n>` pull request gets its `queue_entries`
  row from the decision lane (`carry` already does this for `undo/<n>`).

## Owner answers

none

## Next

- `carry` in `b42_auto::undo` with `LiveReverter::from_host` fits the merged
  case. It needs `Work.merged` with the merge commit SHA.
- `decision_items` is unique per repository, pull request, path and question:
  asking again on the same pull request has to move or replace the old row.
- A second pass must open no second `keep/<n>` or `undo/<n>` pull request and
  commit nothing twice.
- That bureau42 answers no item of `keep/` and `undo/` pull requests is already
  done in `classify.rs` and `b42-wire/src/auto.rs`, by the branch name in the
  queue entry.
