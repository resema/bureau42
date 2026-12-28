# Handoff: Cut #209

## State

- Wrote `docs/features/209/stories.toml` with four stories. `s1` (rule and
  storage) and `s2` (issue reader) run side by side, then `s3` (intake), then
  `s4` (`b42 adopt`).
- `s4` could be built beside `s3`. It is put after it so that the last story
  completes the acceptance demo.
- Every new requirement, SYS-150 to SYS-157, is built by a story.
- The author check of PR #207 is still not in this checkout.
- No code, test, requirement or design document changed. Nothing was run.

## Assumptions

- ASSUMPTION: #207 is merged before `s3` is built. If it is not, `s3` adds the
  author check and the "told once" Inbox item itself.
- ASSUMPTION: without #207, the owner is the owner part of `owner/name`. This
  does not fit a repository of an organisation.
- ASSUMPTION: the filter sits in `crates/b42-wire/src/github.rs`, as the design
  says, so the two listing tests in `forge.rs` change with `s3`.
- ASSUMPTION: `b42d` can hand the GitHub adapter the database from
  `b42d/src/main.rs` or `daemon.rs`, with no change to the lanes' crates.
- ASSUMPTION: the `gh` output used in the tests of `s2` may be written by hand
  from GitHub's API documentation; nobody has recorded a real answer.
- ASSUMPTION: no new crate dependency is needed, so no `Cargo.toml` changes.

## Owner answers

none

## Next

- Before building `s3`, check that #207 is on the default branch. If it came
  in, it may have changed the two tests named in `s3`, added tests with fake
  issues that have no author history, or touched files outside the paths of
  `s3`. The plan then needs a new look.
- `s1` adds a migration and `s3` changes `github.rs`. Both are protected paths
  and merge only on the owner's word.
- `s2`: compare the fake answers with one real `gh` answer before trusting
  them.
