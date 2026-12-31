# Story pass of F179: Build step

## State

- `pass` in `crates/b42-auto/src/decide.rs` is written; no `todo!()` is left.
  No test file was changed.
- A pass takes the 3 oldest open items without an `auto_left` row of this
  period and handles them side by side.
- Each write (answer and record, or `auto_left`) is one transaction. It writes
  only if auto mode is on in the same period, no deploy holds and the item is
  open. The once-only limits are checked before the run and again in it.
- The records hold `item_case` as `intent`, `cut`, `question`,
  `protected-path`, `deploy`, `retry` or `permission`, and `thing` as
  `bug 1`, `feature 1`, `story 1/pass`, `acceptance 1`,
  `question <repo>#<pr> <path> <q_id>`, `deploy <sha>` or `run 1`.
- Nothing calls `pass` yet.

## Assumptions

- ASSUMPTION: the assumptions in `pass-test.md` hold; the code follows them.
- ASSUMPTION: "up to 3 open items" counts items, also those left without a run.
- ASSUMPTION: `why`, `note` and `undo` are cut to 4000 characters. Newline and
  tab stay.
- ASSUMPTION: a proposal without a `why` or an `undo` text leaves the item.
- ASSUMPTION: `changes_adr_or_str` gates intent, cut, protected path and open
  question only, and `data_loss` deploy and protected path only.
- ASSUMPTION: a `note` is written with `send back` and `deny` only.
- ASSUMPTION: when the head of an intent or cut moved, no `auto_left` row is
  written, so a later pass judges the new head.
- ASSUMPTION: any other error of an item, a failed write of the record
  included, leaves it with an `auto_left` row.
- ASSUMPTION: the run of an open question gets no diff.

## Owner answers

none

## Next

- `decide-run` implements `Decider`, `GitHub` and `RunningBuild` and calls
  `pass`. `GitHub::compare` must set `Changes::complete` to false for a cut
  list, and give the content of new migrations.
- Not done: the classify handoff asks to leave a `decision` item whose pull
  request is on an `undo/` or `keep/` branch that was never queued. `Pull` has
  no branch, and an open question reads no pull request. A later story has to
  add the branch to the port and check it.
- The three runs of a pass start together and the pass waits for all of them.
