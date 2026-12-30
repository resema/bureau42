# Handoff: question-cleanup, Build step (feature #201)

## State

- `b42_wire::question::withdraw` answers `cleared` on each open question item
  whose work is dropped or done, or whose issue is closed. It appends `cleared`
  to the options, sets `answered_at` and writes a note. It reads each issue at
  most once a pass. A failed read is logged and leaves the item open.
- `IssueForge::issue_closed` returns `Ok(false)` by default; `GitHub` reads
  `GET repos/<owner/name>/issues/<n>` and its `state`.
- `b42d` runs the pass every 30 seconds. No test covers this wiring.
- `b42 demo reset` is unchanged: question items carry `repo_id`, so
  `clear_live_state` already deletes them and their rows cascade. The Test step
  reports checking this with a throwaway test.
- No committed test covers demo reset with questions present, although the
  spec's "Done when" asks for one. The Build step may not add test files.
- `cargo nextest run --profile ci` for `b42-bug`, `b42`, `b42-board`,
  `b42-feature`, `b42-wire`, `b42d`, `b42-queue` and `b42-acceptance`: 1053
  passed, the 14 new ones among them. `cargo clippy` with `-D warnings` passes
  for `b42-bug`, `b42-wire` and `b42d`. `cargo fmt --all` was run.

## Assumptions

- ASSUMPTION: done means a bug `done`, a feature `accepted`, a story
  `shipped`, an acceptance `accepted`. Dropped means a bug in `exception` with
  detail `dropped`, and state `dropped` for the other three.
- ASSUMPTION: the stories and the acceptance of a dropped feature are dropped
  work, whatever their own state.
- ASSUMPTION: a `satisfied` story with an open question is not done, so its
  item stays open.
- ASSUMPTION: the issue of a story and of an acceptance is the feature's.
- ASSUMPTION: the pass runs every 30 seconds, like the other passes.
- ASSUMPTION: the note on a cleared item is `closed by b42d: the work is
  dropped or done, or its issue is closed`.

## Owner answers

none

## Next

- QUESTION: No committed test shows that `b42 demo reset` succeeds with
  questions present and leaves those of other repositories; should one be added
  (`crates/b42/tests/question_demo_reset.rs`) before this story counts as done?
- Each pass reads GitHub once for every issue of live work that has an open
  question.
- As arc42 06 says, `cleared` does not settle: work whose issue was closed by
  hand stays held, also after the issue is reopened.
