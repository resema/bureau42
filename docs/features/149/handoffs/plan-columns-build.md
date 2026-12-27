# Handoff: Build 149/plan-columns

## State

- Added `crates/b42-store/migrations/0042_roadmap.sql`: `features.next_rank`
  and `features.started_at`, the sequence `features_next_rank_seq`, the tables
  `plan_view`, `requirements`, `feature_requirements` and `requirement_heads`,
  and the switch of ADR-0030 point 6.
- Ran `b42-postgres`, then
  `cargo nextest run --workspace --profile ci --no-fail-fast`: 1018 passed,
  1 skipped.
- A first version also inserted the `plan_view` row. That failed
  `b42-board::cost`
  `sys45_the_db_pane_of_an_empty_database_watches_nothing_and_has_no_heartbeat`,
  which expects no rows in any table, so the insert is gone.

## Assumptions

- ASSUMPTION: `plan_view` starts empty and holds at most one row (`id` is 1).
- ASSUMPTION: deleting the selected feature keeps the `plan_view` row and
  clears `feature_id`. `link` and `open_window` are free text and stay.
- ASSUMPTION: the switch sets `started_at` to the time of the migration, not to
  when the feature really started.
- ASSUMPTION: a requirement ID is unique per repository and feature (or the
  default branch), and there is one head for each of these.
- ASSUMPTION: `feature_requirements` needs no repository, since the feature
  names it.

## Owner answers

none

## Next

- A writer of `plan_view` has to make the row when it is missing:
  `insert into plan_view (feature_id) values ($1)
  on conflict (id) do update set feature_id = excluded.feature_id`.
  A reader has to take no row as nothing selected.
- Ranks come from `nextval('features_next_rank_seq')`.
- The database removes a feature's rows only when the feature is deleted.
  Removing them when a feature is dropped (arc42 05) is left to
  `requirements-pass`.
