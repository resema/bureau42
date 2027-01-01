# Handoff: fix #419

## State

- The pass of auto mode now leaves every item about a thing with an undone
  decision, with the reason `the owner undid a decision on it`
  (`crates/b42-auto/src/decide.rs`, `crates/b42-auto/src/undo.rs`).
- It checks before the deciding run, and again when it writes the answer.
- An open undo is handled as before: skipped, nothing written.
- A re-asked question sits on a new pull request, so its thing differs. The
  existing check for `undo/` branches (`crates/b42-wire/src/auto.rs`) leaves it
  in the live daemon. This is unchanged.
- Added one sentence on the rule to `docs/arc42/06-runtime-view.md`.
- Ran nextest for `b42-auto` and every crate that depends on it: 1611 tests,
  all passed, the five named ones among them. Clippy on `b42-auto` and the
  format check passed. No test file was changed.

## Assumptions

- ASSUMPTION: the thing stays the owner's in all later periods of auto mode.
- ASSUMPTION: an undo in any state counts, `failed` too.
- ASSUMPTION: every case of the thing counts, for example a `cut` item after an
  undone `intent`.
- ASSUMPTION: a story with the same id in a reloaded plan is the same thing.

## Owner answers

none

## Next

- `crates/b42-auto/**` is a protected path, so the change asks the owner before
  it merges.
- No test covers an undo that ended as `failed`, another case of the same
  thing, or an undo carried out during the deciding run.
- The default cargo cache is not writable here, so the runs used
  `CARGO_HOME=/tmp/cargo-home`.
