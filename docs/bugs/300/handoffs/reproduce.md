# Reproduce #300: lost approval of a replaced deploy offer

## State

- Added two tests to `crates/b42-wire/tests/deploy.rs`. Both fail now.
- `sys66_a_replaced_offer_is_closed_as_superseded_not_deleted`: the replaced
  item is not in the Inbox, not even among the answered ones.
- `sys66_an_approve_of_a_replaced_offer_deploys_the_newest_one`: the approve
  returns `Err(UnknownId)`.
- Ran `b42-wire`, `b42d` and `b42-acceptance` after `cargo build -p b42`:
  126 tests, 124 passed, only the two new tests fail.
- The fix is not made. No product code changed.
- The issue says no test covers the replacement. The code differs:
  `sys66_one_item_offers_a_green_main_and_only_approve_deploys` replaces an
  offer and checks that one item is open. No test checked the replaced item or
  a late answer.

## Assumptions

- ASSUMPTION: a late `approve` on the replaced id succeeds (`Ok`) and the next
  pass starts the newest commit.
- ASSUMPTION: the replaced item has the answer `superseded` and its note holds
  the successor's id.
- ASSUMPTION: the carried approval is recorded on the newest item: answer
  `approve`, and its note holds the replaced item's id.
- ASSUMPTION: the tests check only that the note contains the id, not the
  wording.

## Owner answers

none

## Next

- The fix must pass both tests. `b42_inbox::store::answer` is what the CLI, the
  TUI and `crates/b42/src/main.rs` call, so a carry there covers all three.
- A closed item counts as answered, so `answer` would by default refuse a late
  `approve` with `AlreadyAnswered`. The fix has to handle this case.
- The tests replace an offer once. The case seen (305 to 319) may span several
  replacements; the fix should follow them to the newest offer.
- QUESTION: Should an `approve` on a replaced offer approve the newest offer?
  The tests assume yes.
- QUESTION: Should a replaced offer stay in the Inbox history, answered
  `superseded`, instead of being deleted? The tests assume yes.
- QUESTION: What should a late `later` on a replaced offer do: only be
  recorded, or also answer the newest offer with `later`? No test covers it.
