# Reproduce #291: the selection cannot leave the done column

## State

Bug reproduced. Three new tests in `crates/b42-board/tests/bug291.rs` fail on
the current code:

- `bug291_j_leaves_a_column_without_a_card_below`: `j` on a `done` card in a
  row of only `done` cards stays there.
- `bug291_k_leaves_a_column_without_a_card_above`: the same for `k`.
- `bug291_every_card_is_reached_from_every_other`: with `h`/`j`/`k`/`l`, F1
  reaches only the two `done` cards.

Ran the tests of `b42-board`, `b42` and `b42-acceptance` after
`cargo build --workspace`: 418 tests, 415 passed, the 3 new ones failed.
`cargo clippy -p b42-board --all-targets -- -D warnings` is clean. No product
code changed.

The log of the rejected attempt showed Postgres messages and job cleanup, but
I found no failing test, format or lint line in it. The reason for that
rejection is not known to me.

## Assumptions

- ASSUMPTION: `k` mirrors `j`; the owner named only "below".
- ASSUMPTION: "next item below in any column" is a card in the next lower row
  that has one, in the column nearest to the current one (ties: the left one).
- ASSUMPTION: the arrow keys stay as they are.
- ASSUMPTION: the tests need no case for the tie rule to show the bug, so they
  do not check it.

## Owner answers

- Bug #291, the owner's words: "the handling should by j/k for up down, and if
  there is no further in the same column, jump to next item below in any
  column. while h/l is for left/right if there are many items in the same row
  over multiple columns".

## Next

Fix `along` in `crates/b42-board/src/plan.rs`: when the column has no card
further that way, take one from the next row that way.

The expected rule does not reach every card in every roadmap. Example, one card
per row: `done`, then `now`, then `done`. `j` and `k` go between the two `done`
cards and skip the `now` card, and no other key leads to it. The reachability
test therefore uses a roadmap where the rule does reach every card.

- QUESTION: In the roadmap `done`, `now`, `done` (one card per row) the rule
  never selects the `now` card from another card. Should `j`/`k` keep to the
  same column as you described, or go to the nearest row with any card, so
  that no card is skipped?
