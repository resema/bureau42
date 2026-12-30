# Fix #291: the selection cannot leave the done column

## State

Fixed in `along` in `crates/b42-board/src/plan.rs`. `j`/`k` still take the next
card in the same column, also in another row. When the column has none that way,
they take a card from the next row that way, in the nearest column (ties: the
left one): its first card going down, its last going up. `h`/`l` and the arrow
keys are unchanged. No test file changed.

Ran `cargo nextest run -p b42-board -p b42 -p b42-acceptance --profile ci`:
418 tests, 418 passed, including the three in `bug291.rs`.
`cargo clippy -p b42-board --all-targets -- -D warnings` is clean.
The tests ran again after `cargo fmt --all`, with the same result.

## Assumptions

- ASSUMPTION: `k` mirrors `j`; the owner named only "below".
- ASSUMPTION: "next item below in any column" is a card in the next lower row
  that has one, in the column nearest to the current one (ties: the left one).
- ASSUMPTION: going up into a cell with several cards takes the bottom one, as
  the mirror of taking the top one going down. No test covers this or the tie
  rule.
- ASSUMPTION: the arrow keys stay as they are.

## Owner answers

- Bug #291, the owner's words: "the handling should by j/k for up down, and if
  there is no further in the same column, jump to next item below in any
  column. while h/l is for left/right if there are many items in the same row
  over multiple columns".

## Next

The rule as described does not reach every card in every roadmap. Example, one
card per row: `done`, then `now`, then `done`. `j` and `k` go between the two
`done` cards and skip the `now` card, and no other key leads to it from them.
The fix follows the described rule and leaves this case as it is.

- QUESTION: In the roadmap `done`, `now`, `done` (one card per row) the rule
  never selects the `now` card from another card. Should `j`/`k` keep to the
  same column as you described, or go to the nearest row with any card, so
  that no card is skipped?
