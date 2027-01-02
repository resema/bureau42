# Reproduce #461: conflicting re-apply is retried and not asked

## State

- Added one failing test,
  `bug461_a_conflicting_reapply_is_asked_once_and_not_retried`, in
  `crates/b42-feature/tests/undo_story.rs`. The fake `UndoHost` there can now
  make `reapply_branch` fail with a conflict. No product code changed.
- The test undoes a merged protected-path approval, merges the revert and
  ticks the story 10 times. It fails because `reapply_branch` is called 10
  times instead of once. The later assertions (one open `exception` item that
  names the story, the branch and the file) are not reached yet.
- Ran `cargo nextest run --profile ci` for `b42-feature`, `b42`,
  `b42-acceptance`, `b42-wire`, `b42-board` and `b42d`: 1295 tests, 1294
  passed, 1 failed (the new one). `cargo fmt --all --check` is clean. Clippy
  was not run.
- The default `CARGO_HOME` was not writable, so the run used
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: a conflict reaches the lane as an error from `reapply_branch`
  with the text `Conflict in: <files>`, as `apply_again` in
  `crates/b42-wire/src/daemon.rs` words it for bugs. The trait returns
  `Result<()>` and has no separate conflict value.
- ASSUMPTION: "naming the story" is met when the item's title or body
  contains the story id `writer`.

## Owner answers

none

## Next

- If the fix gives `reapply_branch` a typed conflict result, the fake in
  `undo_story.rs` has to return it. The fake in
  `crates/b42-feature/tests/undo.rs` and those in
  `crates/b42-wire/tests/undo_feature.rs` and `undo_story.rs` must then match
  the new signature too.
- `crates/b42-feature/src/shape.rs` also calls `reapply_branch` (feature
  lane). The new test covers the story lane only.
- On `main` I found `impl UndoHost` only in test fakes, so check where the
  live host is before relying on its error text.
- The test does not cover what happens after the item is answered: the bug
  report names no options.
