# Bug #247: fix handoff

## State

A roadmap card now says it waits for the owner only while the feature's Inbox
item is open. It names the item as the inbox pane does:

- `◆ waits for you: Inbox #12 · stories` (for `shaped`: `draft`)
- `! waits for you: Inbox #12 · exception`

Without an open item a `shaped` or `cut` card shows:

- `cut · waits for the Check step`, or `... the Check step is running`;
- `last Check failed: over budget` (or `timed out`, `agent error`, ...), when
  the latest Check run failed;
- `plan window 57 % + 62 % · frees 01:30`, or `usage limit hit · frees 01:30`,
  when a new run would be held now.

An item that is answered but not yet acted on shows `answered, not moved on
yet`. An `exception` without any item shows just its state.

The loader (`crates/b42-board/src/db.rs`, `load_plan`) reads this; the text is
in `plan_render.rs`. The demo feature F21 points at demo item 21.

The two tests of `bug247.rs` and the whole workspace suite pass (1279 passed,
3 skipped). `cargo fmt --check` and clippy with `-D warnings` are clean. The
other card texts (failed Check, running Check, plan window, open item) were
checked once with a temporary test that is not committed.

## Assumptions

- ASSUMPTION: "the text leads to that item" is met by naming its number,
  `Inbox #12`. The card is not a link and has no key that opens the item.
- ASSUMPTION: the card wording above is acceptable; the issue gives none.
- ASSUMPTION: the plan window on a card is what the run guard says now, not
  what the daemon logged. To ask it, `load_plan` takes the plan window lock for
  a moment and rolls back. It does so only when a card waits for a Check run.
- ASSUMPTION: without a usage reading recent enough for the guard, the card
  leaves the plan window out and does not report the usage as unreadable.
- ASSUMPTION: a deploy that holds new steps is not shown on the card.

## Owner answers

none

## Next

- No committed test covers the open item, the failed Check or the plan window
  texts. The fix step did not add tests.
- Between a finished Check and the raised item (or the T2 auto-pass) a card can
  still say for a moment that it waits for the Check step.
