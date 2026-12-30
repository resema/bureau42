# Handoff: accept-questions, Build step (feature #201)

## State

Built, in `crates/b42-feature/src/accept.rs`.

- An accepted Accept handoff records its questions in one transaction with the
  stored handoff and the `accepts` row, after the branch is pushed. Then each
  new item gets its toast.
- `gate` runs before the Accept step and before queueing, from `green` and from
  `queued` without an entry. A held lane returns `Waiting`.
- When `gate` wrote and a pull request exists, its description is rebuilt.
- An Accept run gets `answers()` as `30-owner-answers.md` in its pack.

Checks: `cargo nextest run --profile ci` for `b42-feature` and the crates that
depend on it (839 passed, 0 skipped), `cargo clippy -p b42-feature
--all-targets -- -D warnings` and `cargo fmt -p b42-feature` are done.

## Assumptions

- ASSUMPTION: a question of a run that passed the paths and handoff checks
  stays, also when CI rejects that run later. It then holds the rerun.
- ASSUMPTION: the pack gets `answers()` whenever there are any, so a first run
  also gets the answered questions of the feature itself. The prompt and the
  playbook are unchanged.
- ASSUMPTION: `head_sha` stays the commit that CI passed, not the answer commit.
  The `Proof:` line of the description keeps naming it.
- ASSUMPTION: a failed toast or description rebuild is printed and does not
  stop the lane. Neither is tried again.

## Owner answers

none

## Next

- A rerun of Accept force pushes `accept/<n>`, so an earlier answer commit is
  no longer on the branch. The later run still gets the answer in its pack.
- After such a rerun, an already open pull request keeps its old description
  unless `gate` writes again. It was not rebuilt on a rerun before either.
