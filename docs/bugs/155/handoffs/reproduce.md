# Reproduce #155: a dropped story blocks its dependants and its feature

## State

- Added two failing tests. No product code changed.
  - `crates/b42-feature/tests/sched.rs`,
    `bug155_a_dropped_story_asks_once_and_go_on_without_builds_the_feature`:
    stories `alpha`, `beta` (after `alpha`) and `gamma`. `alpha` is dropped,
    then `gamma` ships. It fails because no Inbox item is raised (0, not 1).
    The later asserts (options, answer, `built`) are not reached yet.
  - `crates/b42-feature/tests/story.rs`,
    `bug155_the_item_that_offers_drop_names_the_stories_that_depend_on_the_story`:
    `importer` comes after `writer`, `archiver` after `importer`. It fails
    because the item of `writer` names neither and says only "independent
    stories go on".
- Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`, after
  `b42-postgres`): 949 tests, 947 passed, these 2 failed, 1 skipped.
- After that run `sched.rs` was reformatted by hand (line breaks only) as
  `cargo fmt --all --check` asked.
- `cargo clippy -p b42-feature --tests` finished without warnings.

## Assumptions

- ASSUMPTION: the answers are `go on without` and `drop`, in that order, as in
  the issue's own ASSUMPTION.
- ASSUMPTION: the words "cannot be accepted" stand for "says that the feature
  cannot be accepted as planned without it". The issue fixes no wording.
- ASSUMPTION: the feature item names stories by their slug (in its title or
  body).
- ASSUMPTION: a scheduler pass raises the feature item and also acts on its
  answer. The test drives only `Scheduler::run_repo`.
- ASSUMPTION: two passes are enough after `gamma` ships, and two after the
  answer.
- ASSUMPTION: the merge queue's drop needs no test of its own, because it
  leaves the same `dropped` state that the scheduler test sets.

## Owner answers

none

## Next

- The scheduler reads only `planned` and `building` features
  (`sched.rs`, `run_stories`). A feature in `exception` has its answer taken by
  `ShapeLane`, which knows `retry` and `drop` only. If the fix moves the
  feature to `exception`, the scheduler test needs that lane too.
- `drop` on the feature item has no test. Today `drop_feature` (`shape.rs`)
  closes the pull request and the issue; the scheduler has no port for that.
- "With no story shipped only `drop` is offered" has no test.
- `satisfied_a_dropped_story_still_blocks_built` (`sched.rs` tests) has a
  dropped story and none waiting for it. It expects `building` after one pass.
  The issue does not say what the item offers in that case beyond the
  ASSUMPTION above.
- The module comment of `sched.rs` (lines 31-33) calls the missing item "an
  open point, not built"; the fix should update it.
