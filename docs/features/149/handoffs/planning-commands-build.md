# Handoff: planning-commands, Build (feature #149)

## State

- `crates/b42/src/main.rs` has `b42 feature earlier|later|park|release F<n>`
  and `b42 milestone remove F<n>`, each with `--repo`. They call the functions
  of `roadmap.rs` and `milestone.rs`.
- `b42 feature list` has the fifth field and the grouped order of the spec.
- `cargo nextest run --workspace --profile ci`: 1079 passed, 1 skipped.
  `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- No test file was touched.
- The CI output given to this step showed only Postgres log lines and
  container cleanup, no failing test. It was not used beyond that.

## Assumptions

- ASSUMPTION: `b42 feature list --json` stays as it was: no column field, and
  the recorded order.
- ASSUMPTION: after a planning command the output says where the feature is,
  as `feature: F25 is next 1` or `feature: F25 is later`.
- ASSUMPTION: `earlier` or `later` that cannot move (first or last of `next`,
  or a feature in `later`) succeeds and changes nothing, as `roadmap.rs` does.
  It is not a refusal.
- ASSUMPTION: a refusal of these commands exits 1, like the refusals of
  `b42 milestone add` and `move`.
- ASSUMPTION: the list computes `next <place>` from one read of all features,
  by `next_rank`, instead of one `roadmap::place` query per feature. The
  column itself comes from `roadmap::column`.

## Owner answers

none

## Next

- `store::Feature` has no `started_at` or `next_rank`, and `store.rs` is
  outside this story. `main.rs` therefore reads the two columns itself.
