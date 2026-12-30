# Handoff: Build 179/classify

## State

- `classify` in `crates/b42-auto/src/classify.rs` is written. No `todo!()` is
  left. No test file was changed.
- It reads an item's kind, options and subject, never its title or body. The
  subject is used only for a `permission` item.
- A case needs one of these:
  - `intent`, `cut`: a feature holds the item.
  - `decision`: a row of `decision_items`.
  - `exception` that a queue entry waits for: a bug, story or feature holds the
    entry. An Accept's entry does not count.
  - other `exception` offering `retry`: a bug, feature, story or Accept holds
    the item.
  - `deploy`: a row of `deploy_offers`.
  - `permission`: the subject is `run <id>` of a row of `step_runs`.
- All else is `Waits` with a reason, also every unknown kind.
- A protected-path or `decision` item waits when its queue entry is on an
  `undo/` or `keep/` branch.
- `cargo nextest run --profile ci` for `b42-auto`, `b42`, `b42-acceptance`,
  `b42-board`, `b42-bug`, `b42-feature`, `b42-queue`, `b42-wire` and `b42d`:
  1094 run, 1094 passed.
- `cargo fmt -p b42-auto` was run. `cargo clippy -p b42-auto --all-targets`
  reported no code warning. It reported three unused dependencies in the
  manifest (`async-trait`, `b42-inbox`, `globset`), which is meant to hold what
  later stories need and is outside this story's paths.

## Assumptions

- ASSUMPTION: the assumptions in `classify-test.md` hold; the code follows
  them.
- ASSUMPTION: the branch of a `decision` item's pull request is known only from
  `queue_entries`. Before that pull request is queued, the item is the open
  question case, whatever its branch is.
- ASSUMPTION: `classify` is called for open items. It does not look at
  `answer`. An id with no item is an error, not `Waits`.
- ASSUMPTION: a `permission` item is a case for any existing run, whatever the
  run's status.

## Owner answers

none

## Next

- The spec says every item of a pull request on an `undo/` or `keep/` branch
  waits. For a `decision` item of a pull request that was never queued, the
  database holds no branch, so `classify` cannot tell. The `pass` story reads
  the pull request from GitHub and should leave such an item when its head
  branch starts with `undo/` or `keep/`.
- `Case` and `Thing` still have no text form. `pass` needs one for
  `auto_decisions.item_case` and `thing`.
