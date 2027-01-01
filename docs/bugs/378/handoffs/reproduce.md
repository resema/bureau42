# Bug #378: reproduce

## State

Three tests show the bug. All three fail on the current code. No product code
changed.

- `crates/b42-board/tests/plan_keys.rs`,
  `bug378_k_on_the_first_and_j_on_the_last_of_next_say_so`: a real database
  with one feature in `next`. `K` and `J` leave no text in the pane.
- `crates/b42-board/tests/plan_keys.rs`,
  `bug378_a_planning_key_that_is_not_allowed_says_why`: `K`, `J`, `p` and `m`
  on demo cards where they are not allowed. It stops at its first case, `K` on
  F20, which says nothing.
- `crates/b42/tests/roadmap_cli.rs`,
  `bug378_b42_feature_earlier_on_the_first_and_later_on_the_last_say_so`:
  `b42 feature earlier F24` exits 0 and prints `feature: F24 is next 1`. It
  stops there, so `later` is not reached yet.

Ran `b42-board`, `b42` and `b42-acceptance` (586 tests). The first run had 16
failures or timeouts: these three, and 13 in `b42-acceptance`. After
`cargo build --workspace`, all 44 tests of `b42-acceptance` passed. The `f149`
failures had said that `b42d` was not built. `cargo fmt --all --check` is
clean.

## Assumptions

- ASSUMPTION: the tests require only a part of each text, so
  `demo F24 is already first in next` passes as well as the short form.
- ASSUMPTION: for `p` on a card in `now` and `m` on a card in `done`, the
  report gives no full text. The tests require only `F20 is in now` and
  `F12 is in done`; the rest of the sentence is free.
- ASSUMPTION: a card in `later` or `done` refuses `K` and `J` with the same
  form as the report's example for `now`.
- ASSUMPTION: the refused CLI command writes nothing, like other refusals.

## Owner answers

none

## Next

- The fix touches `swap` in `crates/b42-feature/src/roadmap.rs` and `plan()`
  in `crates/b42-board/src/plan.rs`.
- The older test `f149_earlier_on_the_first_and_later_on_the_last_change_nothing`
  accepts a refusal, so an error from `swap` keeps it green.
- `m` is also not allowed when there is no milestone to move to. The report
  gives no text for that case and no test covers it.
