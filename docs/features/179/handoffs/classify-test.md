# Handoff: Test 179/classify

## State

- Tests are in `crates/b42-auto/tests/classify.rs`: 22 tests, all with the
  prefix `f179_`. 13 show a case; 9 show what waits.
- Stub with `todo!()`: `crates/b42-auto/src/classify.rs`. It declares the API
  the tests use: `classify(&PgPool, item) -> anyhow::Result<Class>`, with
  `Class`, `Classified { case, thing, options }`, `Case` and `Thing`.
- `cargo nextest run --profile ci` for `b42-auto`, `b42`, `b42-acceptance`,
  `b42-board`, `b42-bug`, `b42-feature`, `b42-queue`, `b42-wire` and `b42d`:
  1094 run, 1072 passed, 22 failed. The failures are the new tests.
- With a temporary body that always answers `Waits`, the 9 "waits" tests
  passed and the 13 case tests failed. So their setup works, loops included.
  The stub is back to `todo!()`.
- `cargo fmt -p b42-auto` was run. Clippy was not run.
- No scenario of the feature's acceptance demo passes through this story
  alone, so there is no test for one.

## Assumptions

- ASSUMPTION: the "open question" case is a `decision` item held by
  `decision_items`. A `question` item (SYS-141) waits, as SYS-146 says.
- ASSUMPTION: `options` are all the options the item offers, as stored and in
  that order, `drop` and `later` included. Which of them bureau42 may answer is
  for the `pass` story to gate.
- ASSUMPTION: `thing` holds database ids: `bugs.id`, `features.id`, a story's
  feature and `story_id`, the key of `decision_items`, the offered commit, or
  `step_runs.id`. A protected-path item's thing is the bug, story or feature
  whose record holds the entry.
- ASSUMPTION: a `retry` exception of the Accept step (held by `accepts`) is a
  case of the feature, with its own thing `Acceptance`.
- ASSUMPTION: a `permission` item has no record that links it to its run, so
  the run is read from the subject `run <id>` that the runner's code writes
  (not the title or body). One that names no run waits.
- ASSUMPTION: the branch of a pull request is `queue_entries.branch`, also for
  a `decision` item (by repository and pull request number).
- ASSUMPTION: an `exception` without `retry` among its options waits, unless it
  is a protected-path item.
- ASSUMPTION: the release of a parked feature raises no Inbox item today. It is
  covered only as an unknown kind (`release`).
- ASSUMPTION: what `classify` returns for an answered or unknown item id is
  left to Build; no test covers it.

## Owner answers

none

## Next

- Read only ids, kind, options and (for a permission) the subject. Never the
  title or body.
- Check the `undo/` and `keep/` branches before the holding record: the tests
  have a bug that holds such an entry.
- A protected-path item is found by `queue_entries.ask_item_id`. The record
  must hold that entry's id (`bugs`, `stories` or `features.queue_entry_id`);
  the same pull request number is not enough.
- Kinds are an allow list. One test drops the kind check of `inbox_items` and
  inserts later kinds that a feature holds.
- `Waits` carries a reason, which `pass` can store in `auto_left.why`. Its
  text is not tested.
- `Case` and `Thing` have no text form. `pass` writes `item_case` and `thing`
  into `auto_decisions`; its paths do not include `classify.rs`, so add a text
  form here if it should live with the types.
