# Handoff: Cut #209

## State

- Revised `docs/features/209/stories.toml` for ADR-0064, which replaces
  ADR-0063. There are now five stories.
- `s1` (rule, storage, text mark) and `s2` (issue reader) have no
  predecessor. `s5` (new: the bug lane fixes the text) follows `s1` and can
  run beside `s2`. Then `s3` (intake), then `s4` (`b42 adopt`).
- `s5` and `s3` both change `b42-bug/src/lane.rs` and `fakes.rs`, so they are
  in a chain. `s4` comes last, so that the command never ships without the
  mark and the last story completes the acceptance demo.
- `s3` now splits `open_bugs` and `intake_bugs`. It no longer changes
  `sys1_open_bugs_lists_issues_not_pull_requests`.
- Every new requirement, SYS-150 to SYS-157, is built by a story.
- The author check of PR #207 is still not in this checkout.
- No code, test, requirement or design document changed. Nothing was run.

## Assumptions

- ASSUMPTION: #207 is merged before `s3` is built. If it is not, `s3` adds the
  author check and the "told once" Inbox item itself.
- ASSUMPTION: without #207, the owner is the owner part of `owner/name`. This
  does not fit a repository of an organisation.
- ASSUMPTION: the filter sits in `crates/b42-wire/src/github.rs`, as the design
  says, so the `open_features` test in `forge.rs` changes with `s3`.
- ASSUMPTION: `b42d` can hand the GitHub adapter the database from
  `b42-wire/src/lib.rs`, `daemon.rs` or `b42d/src/main.rs`.
- ASSUMPTION: the `gh` output used in the tests of `s2` may be written by hand
  from GitHub's API documentation; nobody has recorded a real answer.
- ASSUMPTION: the migration's mark on older bugs can be tested inside the
  paths of `s1`.
- ASSUMPTION: no new crate dependency is needed, so no `Cargo.toml` changes.

## Owner answers

none

## Next

- Before building `s3`, check that #207 is on the default branch. If it came
  in, it may have changed the test named in `s3`, added tests with fake issues
  that have no author history, filtered the listing behind `open_bugs`, or
  touched files outside the paths of `s3`. The plan then needs a new look.
- `s1` adds a migration and `s3` changes `github.rs`. Both are protected paths
  and merge only on the owner's word.
- `s2`: compare the fake answers with one real `gh` answer before trusting
  them.
