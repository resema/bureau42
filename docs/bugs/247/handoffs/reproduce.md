# Bug #247: reproduce handoff

## State

Two tests in `crates/b42-board/tests/bug247.rs` show the bug. Both fail on the
current code. No product code is changed. Each loads the plan from Postgres with
one started feature and no Inbox item, then renders the roadmap.

- `bug247_a_cut_card_without_an_item_names_the_check_not_the_owner`: the card
  says "◆ waits for you: approve the stories". It should not say it waits for
  the owner, and should name the Check step.
- `bug247_a_shaped_card_without_an_item_does_not_wait_for_the_owner`: the card
  says "◆ waits for you: approve the draft".

`cargo fmt --all --check` and clippy (the new test, `-D warnings`) are clean.
Only the new tests were run, not the whole workspace.

## Assumptions

- ASSUMPTION: a `cut` card with no Inbox item, and no step run recorded, names
  the Check step with the word "Check".
- ASSUMPTION: the wording for a `shaped` card without an item is free. The test
  only rules out "waits for you:".

## Owner answers

none

## Next

- The tests do not cover the rest of "Wanted": the text that leads to an open
  item, the plan window and until when, and a failed Check. Their wording is
  not given.
- An item counts only while open: `features.inbox_item_id` points at an
  `inbox_items` row with `answer is null`. `load_steps` in
  `crates/b42-board/src/db.rs` already asks this as `needs_you`. `load_plan`
  does not.
- `f149_the_roadmap_shows_the_demo_features_in_rows_and_columns` expects
  "waits for you" on the demo card F21. The demo data will need an open item
  for it.
- A grep found no stored record of a run held by the plan window:
  `crates/b42-wire/src/features.rs` only logs it. `usage::plan_window` in
  `b42-store` gives the current window, not the "expected" share the guard adds.
