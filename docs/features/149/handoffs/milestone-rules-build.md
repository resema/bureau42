# Build handoff: story milestone-rules of feature #149

## State

- `milestone::remove` is written. It clears the milestone of a feature that has
  one and is not accepted, and refuses otherwise.
- `add`, `move_to` and `create_with` refuse an accepted feature. The state check
  is part of each `update`, so a refused call writes nothing. `create_with`
  rolls back its transaction, the new milestone included.
- The refusal reads `<repo> F<n> is accepted; its milestone cannot change`.
- The milestone pass code is unchanged.
- `cargo nextest run --workspace --profile ci`: 1020 passed, 1 skipped.
- `cargo fmt --all --check` and clippy on `b42-feature` (all targets, warnings
  denied) are clean.

## Assumptions

- ASSUMPTION: refusing accepted features narrows SYS-51 (not confirmed by the
  owner).
- ASSUMPTION: the accepted refusal wins over "already in milestone" and over
  "has no milestone".
- ASSUMPTION: `remove` on a feature without a milestone says only
  `<repo> F<n> has no milestone`, with no hint to use another command.
- ASSUMPTION: the CI output given to this step (Postgres server log lines) shows
  no separate failure to fix. The listed tests failed on the missing code, and
  the whole suite passes locally.

## Owner answers

none

## Next

- `remove` has no CLI command yet: `b42 milestone remove` is in
  `crates/b42/src/main.rs`, outside this story's paths.
