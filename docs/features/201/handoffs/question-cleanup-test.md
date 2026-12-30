# Handoff: question-cleanup, Test step (feature #201)

## State

14 tests in `crates/b42-wire/tests/question_withdraw.rs`; all fail with "not
yet implemented".

Stubs, each body `todo!()`:

- `crates/b42-wire/src/question.rs` (new): `withdraw(pool, forge)`.
- `crates/b42-wire/src/lib.rs`: `pub mod question;`.
- `crates/b42-bug/src/ports.rs`: `IssueForge::issue_closed(repo, issue)` with
  a default body.

The demo reset part of the spec already works on the default branch, so there
is no test for it: it could not fail. Question items carry `repo_id`, so
`clear_live_state` deletes them, and their `questions` rows cascade. I checked
this with a throwaway test (two repositories, a bug and a feature question
each; only the reset repository's rows and items went) and deleted it. No
committed test covers this point.

Run: `cargo nextest run --profile ci` for `b42-bug`, `b42`, `b42-board`,
`b42-feature`, `b42-wire`, `b42d`, `b42-queue` and `b42-acceptance`: 1039
passed, 14 failed (the new ones). `cargo fmt --all --check` passes.

## Assumptions

- ASSUMPTION: the pass is `b42_wire::question::withdraw(&PgPool,
  &dyn IssueForge) -> Result<()>` and covers every repository.
- ASSUMPTION: done means a bug `done`, a feature `accepted`, a story
  `shipped`, an acceptance `accepted`. Dropped means a bug in `exception` with
  detail `dropped`, and state `dropped` for the other three.
- ASSUMPTION: a `satisfied` story with an open question is not done (arc42 06
  "A held story"), so its item stays open.
- ASSUMPTION: a story of a dropped feature is dropped work.
- ASSUMPTION: the issue of a story and of an acceptance is the feature's.
- ASSUMPTION: the cleared item has `answered_at` set. The tests ask for no
  note; the observer writes one.
- ASSUMPTION: a failed read leaves that work's item open. The tests accept
  both `Ok` and `Err` from such a pass.

## Owner answers

none

## Next

- `b42d/src/main.rs` must run `withdraw` in its loop with the GitHub forge. No
  test covers this wiring: `b42d` has no test path in this story.
- `GitHub` must override `issue_closed`; the tests read
  `GET repos/<owner/name>/issues/<n>` and its `state`.
- The default of `issue_closed` must return `Ok(false)`.
- `demo.rs` needs no change for the spec as far as the check above shows.
