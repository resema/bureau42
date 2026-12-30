# Handoff: Build 179/author

## State

- An answer carries its author: `answer` writes `owner`, the new
  `answer_as_bureau42` writes `bureau42`, both under the same rules (SYS-10).
- `author_words` words the author. `answered` and `store::answered_by` read it
  from the item's row and its record.
- Item views: `b42 inbox list --all` ends an answered line with
  `(answered by ...)`. JSON has `author` only for bureau42's unkept answers.
- Queue: `sent back by <author>` and `dropped by <author>`. A lane reads
  `<author>: <note>` for bureau42, the note alone otherwise.
- Decisions: bureau42's commit reads `decided by bureau42 in auto mode
  (ASSUMPTION)`. The line under the table reads `ASSUMPTION (<date>): decided
  by <author>: <note>`, also without a note.
- `protect::approved` (also for earlier entries) honours bureau42's approve
  only when the record's fingerprint is that of the whole diff.

## Assumptions

- ASSUMPTION: a decision the owner kept counts like the owner's approval, so it
  is judged by the protected files only.
- ASSUMPTION: a bureau42 approval marked `undone` never counts.
- ASSUMPTION: without a record, a bureau42 approval does not count, and the
  words for bureau42 lack the decision number.
- ASSUMPTION: a cut diff has no whole-diff fingerprint, so no unkept bureau42
  approval covers it.
- ASSUMPTION: after the queue renumbers migrations, the whole diff differs, so
  a bureau42 approval asks again.
- ASSUMPTION: the fingerprint is the sorted list as JSON text, not a hash.
- ASSUMPTION: the texts and forms not given by the spec (`answered by`,
  `dropped by`, the date on the `ASSUMPTION` line) are free to choose.

## Owner answers

none

## Next

- The `pass` story must write the record in the same transaction as
  `answer_as_bureau42`. Its `fingerprint` is `diff_fingerprint` over the diff
  of the default branch and the head: every path with its blob, and the old
  path of a rename with `None`. It must match `whole` in
  `crates/b42-queue/src/protect.rs`.
- The board's inbox does not say who answered: `b42-board` is outside this
  story.
- The lanes and playbooks still say `owner` for some notes (arc42 08 "Who
  answered"). That is not part of this story.
- QUESTION: should a bureau42 approval of a protected path that you `keep`
  hold like your own (protected files only)? It is built that way. The other
  choice is that it still needs the whole diff to be the judged one.
