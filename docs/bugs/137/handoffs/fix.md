# Fix #137: shipped stories count in "shipped today"

## State

- `b42 status` and the board now count bugs done today and stories in state
  `shipped` with a `shipped_at` of today. The board lists both, newest first.
- The cost is the plan usage of the step runs of those bugs and stories.
- The rule and the cost query are in one place, used by both:
  `crates/b42-store/src/shipped.rs` (new).
- A shipped story shows on the board as `demo F4.2` with its title, the minutes
  from `started_at` to `shipped_at`, its PR, merge commit and typed-into mark.
- No test file changed. After `b42-postgres`, the full run
  (`cargo nextest run --workspace --profile ci --no-fail-fast`) had 937 tests
  passed and 1 skipped, including both `bug137_` tests.
- `cargo clippy --workspace --all-targets -- -D warnings` is clean.

## Assumptions

- ASSUMPTION: a shipped story counts as one item, and its cost is all its step
  runs, whatever day they ran.
- ASSUMPTION: feature runs without a `story_id` (such as `shape`) are not part
  of the cost.
- ASSUMPTION: stories in state `satisfied` are not counted. They get a
  `shipped_at` too, but the issue names only state `shipped`.
- ASSUMPTION: a story without `started_at` shows 0 min.
- ASSUMPTION: "today" for stories has the same day boundary as for bugs
  (`date_trunc('day', now())`, the database session's time zone).

## Owner answers

none

## Next

- The issue quotes `1 shipped 0.36 pu` for the day; the tests use their own
  figures, and the real demo database was not checked.
- If `satisfied` stories should count as shipped, change `story_today` in
  `crates/b42-store/src/shipped.rs`.
