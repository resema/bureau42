# Handoff: Test 149/order-rules

## State

- The tests are in `crates/b42-feature/tests/roadmap.rs`: 25 tests named
  `f149_...`, on a `TestSchema` except the four pure column tests.
- Stubs, every body `todo!()`: `crates/b42-feature/src/roadmap.rs` (new), and
  one added line `pub mod roadmap;` in `crates/b42-feature/src/lib.rs`.
- Ran `cargo nextest run --workspace --profile ci --no-fail-fast`: 1032
  passed, 25 failed (the new tests), 1 skipped.
- The 25 tests passed once against a throwaway implementation, which is not
  committed. The stubs were restored afterwards.
- No scenario of the acceptance demo in `feature.md` passes with this story
  alone: each needs the commands, the lane or the pane.

## Assumptions

- ASSUMPTION: the API is that of the stubs. `column(state, started, ranked)`
  is pure and returns `None` for not shown. `place` counts from 1 over all
  repositories and is `None` outside `next`. `claim(pool, repo_id)` returns
  the feature's id, or `None`. `unclaim(pool, feature)` undoes a claim.
- ASSUMPTION: a feature that is not `idea` but has no `started_at` counts as
  started: park, release, earlier and later refuse it with `F25 has started`.
- ASSUMPTION: the refusal holds the reference by issue number (`demo F25 has
  started` passes), as `milestone.rs` names features.
- ASSUMPTION: `next` holds only `idea`s with a rank and no `started_at`.
  Started, accepted and dropped features that still have a rank take no place,
  are skipped by earlier and later, and are never claimed.
- ASSUMPTION: `claim` does not check `feature_cap`; that is `lane-order`.
- ASSUMPTION: earlier on the first and later on the last change nothing. They
  may return `Ok` or a refusal, but no database error.
- ASSUMPTION: not tested, so free: release of a feature already in `next`,
  park of a parked one, earlier or later of a parked one, and any call on an
  accepted or dropped feature beyond the above.

## Owner answers

none

## Next

- `f149_a_reorder_is_one_transaction_under_an_advisory_lock` locks one of two
  rows from outside and calls `earlier`. While it waits, it must have written
  nothing visible and hold exactly one granted advisory lock. So take the
  advisory lock before touching rows, and use the pool's connection for the
  whole transaction.
- The concurrent claim tests hold an uncommitted update of one row for 500 ms.
  A check followed by an unconditional write fails them: lock the rows
  (`for update`) or make each write conditional and roll back when it misses.
- A claim does not have to take the advisory lock. A reorder therefore has to
  guard against a claim of either of the two rows it swaps.
- Ranks come from `nextval('features_next_rank_seq')`.
