# Test handoff: story milestone-rules of feature #149

## State

- Six new tests, all named `f149_*`, are appended to
  `crates/b42-feature/tests/milestone.rs`. No existing line changed.
- One stub: `remove(pool, feature) -> Result<()>` with body `todo!()` in
  `crates/b42-feature/src/milestone.rs`.
- Run of `cargo nextest run -p b42-feature --test milestone --profile ci`:
  15 tests, the 6 new ones fail, the 9 existing ones pass. The whole
  workspace suite was not run.
- The three `remove` tests stop at `todo!()` (`remove` success, without a
  milestone, accepted). The `add`, `move_to` and `create_with` tests fail
  because the call succeeds on an accepted feature today.
- The milestone pass has no new test; the existing `pass::sys52_*` tests
  cover "behaves as before".

## Assumptions

- ASSUMPTION: the signature is
  `pub async fn remove(pool: &PgPool, feature: i64) -> anyhow::Result<()>`.
- ASSUMPTION: the refusal of an accepted feature contains the word
  `accepted` and the reference (`demo F1`). This holds for `add` also when
  the feature already has a milestone, so the accepted refusal wins over
  "already in milestone".
- ASSUMPTION: `remove` on a feature without a milestone names it by its
  reference and says `no milestone`, as the other refusals in this module do.
- ASSUMPTION: "write nothing" means every column of every row in `features`
  and `milestones` is unchanged, `updated_at` included.
- ASSUMPTION: refusing accepted features narrows SYS-51 (marked so in the
  story and the feature; not confirmed by the owner).

## Owner answers

none

## Next

- Implement `remove` and the accepted refusal in `milestone.rs`.
- `create_with` must refuse an accepted feature with and without a
  milestone, and roll back the milestone and earlier features.
- The CLI command `b42 milestone remove` is outside this story's paths.
