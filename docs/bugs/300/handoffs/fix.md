# Fix #300: lost approval of a replaced deploy offer

## State

- A replaced offer is no longer deleted. It is answered `superseded`, by
  `bureau42`, with the note `superseded by #<successor>`. `superseded` is added
  to its options, so no database migration is needed.
- `b42_inbox::store::answer` accepts a late answer on such an offer, so the
  CLI, the TUI and the board are all covered.
- A late `approve` approves the newest offer, over any number of replacements.
  The newest item's note names the replaced id, and the replaced item's note
  records the late answer.
- A late `later` is only recorded on the replaced item. The newest offer stays
  open.
- If the newest offer is already answered `later`, a late `approve` is recorded
  on the replaced item and reported as already answered. Nothing is deployed.
- The milestone report leaves `superseded` items out, so that replacements do
  not count as owner touches.
- arc42 05 no longer says that a superseded offer is deleted.
- Both named tests pass. The tests of `b42-inbox`, `b42-wire` and the crates
  that depend on them pass: 1155 passed, 1 skipped.
- No test covers a late `later`, a chain of several replacements, a late
  `approve` after a `later`, or the milestone report's exclusion.
- Offers deleted before this fix (such as 305) are not brought back.

## Assumptions

- ASSUMPTION: a late `approve` approves the newest offer, because the newer
  commit holds all of the older one.
- ASSUMPTION: a replaced offer stays in the Inbox history as `superseded`.
- ASSUMPTION: a late `later` does not answer the newest offer, because the
  owner has not seen what it holds.
- ASSUMPTION: a `later` on the newest offer is not overridden by a late
  `approve` of an older one.

## Owner answers

none

## Next

- QUESTION: Should an `approve` on a replaced offer approve the newest offer?
  The fix does so.
- QUESTION: Should a replaced offer stay in the Inbox history, answered
  `superseded`, instead of being deleted? The fix keeps it.
- QUESTION: Should a late `later` on a replaced offer also answer the newest
  offer with `later`? The fix only records it.
- QUESTION: Should a late `approve` override a `later` already given on the
  newest offer? The fix does not.
