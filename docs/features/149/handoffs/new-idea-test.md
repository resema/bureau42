# Handoff: Test 149/new-idea

## State

- Six new tests, appended to `crates/b42/tests/feature.rs`, all named `f149_*`:
  the demo "a new idea in a milestone", title and body as intake records them,
  the unknown milestone, the failed write after the issue (the record, and only
  the milestone), and the public function with and without a milestone.
- One stub, in `crates/b42/src/feature.rs`: `new_idea` (body `todo!()`), with
  `use sqlx::PgPool;`.
- "The command without the option as before" has no new test. It passes today
  and is covered by `sys16_b42_feature_opens_an_issue_labelled_feature`, which
  runs without a database, and by
  `sys16_b42_feature_with_empty_text_is_refused_without_calling_gh`.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1125
  passed, 6 failed (the new ones), 1 skipped.
- `cargo fmt --all --check` is clean. Clippy was not run.

## Assumptions

- ASSUMPTION: the public function is
  `new_idea(forge, repo, text, milestone: Option<(&PgPool, i64)>)` and returns
  the `NewIssue`. The spec names no signature. The pool comes with the milestone
  so that the command without the option still needs no database.
- ASSUMPTION: without a milestone nothing is recorded; intake does it later, as
  today.
- ASSUMPTION: `--milestone` takes `M1` or `1`, as `b42 milestone add` does.
- ASSUMPTION: with `--milestone` the command still prints
  `feature: F<n> <url>`; the test allows more output around it.
- ASSUMPTION: the message for an unknown milestone is `no milestone M<n>`, as
  `milestone.rs` words it. Refusals are any non-zero exit.
- ASSUMPTION: the message after a failed write contains
  `intake records the feature without a milestone` and `b42 milestone add`, on
  stderr, with a non-zero exit. This holds whether the record or the milestone
  write failed.

## Owner answers

none

## Next

- `crates/b42/src/main.rs` needs `--milestone` on `FeatureArgs`. The tests make
  a write fail with a Postgres trigger on `features`.
- "As intake would" is the state `idea` with the issue's title and body, as
  `title_and_body` splits the text. `b42_feature::store::insert_new` does that.
- The milestone check comes before any issue is created.
