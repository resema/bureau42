# Handoff: Build 149/order-rules

## State

- `crates/b42-feature/src/roadmap.rs` has the bodies of `column`, `place`,
  `release`, `park`, `earlier`, `later`, `claim` and `unclaim`. No `todo!()`
  is left. `lib.rs` needed no change.
- `release`, `park`, `earlier` and `later` lock the row (`for update`) before
  they check it, so a claim that runs at the same time is seen.
- `earlier`, `later` and `claim` also take one advisory lock per schema.
  Without it a claim that waits on a swap could take the feature that is no
  longer first.
- `b42-postgres` then `cargo nextest run --workspace --profile ci`: 1057
  passed, 1 skipped. `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo fmt --all --check` are clean.
- The CI log in the step's input shows only database server output, no named
  test failure. I read it as the run with the stubs (`ASSUMPTION` below).

## Assumptions

- ASSUMPTION: the CI output given to this step is the expected failure of the
  Test commit; the part shown names no other cause.
- ASSUMPTION: the refusal reads `demo F25 has started`, with the repository
  name and the issue number.
- ASSUMPTION: an accepted feature is refused as started, and a dropped one
  with `demo F25 is dropped`.
- ASSUMPTION: `release` of a feature already in `next` keeps its place.
  `park` of a parked feature, and `earlier` or `later` of a parked one, or
  past either end, change nothing and return `Ok`.
- ASSUMPTION: `unclaim` clears `started_at` whatever the state is. The caller
  decides whether a claim may be undone (ADR-0030 point 5).
- ASSUMPTION: these writes do not touch `features.updated_at`.

## Owner answers

none

## Next

- `claim` does not check `feature_cap`; the lane does (`lane-order`).
- `claim` returns `None` when the repository has nothing in `next`.
- A refusal is an `anyhow` error whose text can be shown to the owner as is.
