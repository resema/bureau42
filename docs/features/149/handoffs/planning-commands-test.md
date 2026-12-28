# Handoff: Test 149/planning-commands

## State

- Tests only, no stubs: they run the built `b42`, so nothing new is needed to
  compile them.
- New file `crates/b42/tests/roadmap_cli.rs`: `release`, `park`, `earlier`,
  `later`, `--repo`, the refusals (started, dropped, unknown, shared number),
  the list's groups and order, and demo "the chat plans" (its list part).
- `crates/b42/tests/milestone.rs`: two added tests for `milestone remove` and
  its refusals.
- Changed `sys16_b42_feature_list_prints_the_recorded_features`: it expects the
  fifth field `later`.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1066
  passed, 13 failed (the 12 new and the 1 changed test), 1 skipped.
- `cargo fmt --all --check` and clippy on `b42` (all targets, warnings denied)
  are clean.
- The previous attempt was rejected for a commit without a failing test in the
  report. Its cause is not known to this step.

## Assumptions

- ASSUMPTION: a refusal is any non-zero exit with the reason on stderr. The
  exit code and the success output are not pinned.
- ASSUMPTION: the reasons are the texts of `roadmap.rs`, `milestone.rs` and
  `b42_board::db::resolve_feature`, passed on as they are.
- ASSUMPTION: `F<n>` also accepts a bare number, and `--repo` takes
  `owner/name` or the repository's name, as `milestone add` does.
- ASSUMPTION: `done`, `now`, `later` and dropped lines keep the order in which
  the features were recorded (`features.id`), also across repositories.
- ASSUMPTION: `next <place>` counts over all repositories
  (`roadmap::place`).
- ASSUMPTION: `b42 feature list --json` is not part of this story.

## Owner answers

none

## Next

- The commands are subcommands of `FeatureCommand` and `MilestoneCommand` in
  `crates/b42/src/main.rs`. `--repo` must work after `F<n>`:
  `args_conflicts_with_subcommands` is set, so each subcommand needs its own.
- `b42 feature list` needs `started_at` and `next_rank`, which
  `store::Feature` does not carry. `roadmap::column` and `roadmap::place` give
  the column and the place; `main.rs` can query the two flags itself.
