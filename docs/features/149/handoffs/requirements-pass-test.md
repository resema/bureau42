# Handoff: Test 149/requirements-pass

## State

- Added 27 tests in `crates/b42-feature/tests/requirements.rs`. All 27 fail
  with `not yet implemented` from the stubs.
- Stubs: `crates/b42-feature/src/requirements.rs` (new: `Status`,
  `RequirementStory`, `Requirement`, `pass`, `read`, `Display` for `Status`)
  and `crates/b42-feature/src/lib.rs` (`pub mod requirements;`).
- The tests have their own fake code host, so `fakes.rs` is unchanged. The
  `b42_bug` fake reports every pull request as merged.
- Ran the test command for the workspace: 1067 passed, 27 failed (the new
  ones), 1 skipped. Also ran `cargo clippy -p b42-feature --all-targets` and
  `cargo fmt --all`.
- Of the acceptance demo, this story serves "a requirement's window"; its
  data and status line are tested, the window belongs to a later story.

## Assumptions

- ASSUMPTION: the API is `pass(&PgPool, &dyn CodeHost, &RepoRef)` and
  `read(&PgPool, repo_id, id) -> Option<Requirement>`.
- ASSUMPTION: the status line is the `Display` of `Status`: `fulfilled`,
  `k of n stories shipped`, `proposed`, `no story yet`.
- ASSUMPTION: `k` counts `satisfied` stories as shipped ones.
- ASSUMPTION: `title` is the heading without the ID. `text` is what follows
  the heading up to the next heading, trimmed, with the `(StR-n ...)` note.
- ASSUMPTION: a SYS names its StR as `(StR-n.` in that note; `str_id` holds
  it. An entry ending `(ADR-0020 decision 2.)` names none.
- ASSUMPTION: links are in number order, stories by feature issue number and
  then story number. A story that builds two serving SYS is listed once.
- ASSUMPTION: `feature` in `Requirement` and in `RequirementStory` is the
  issue number, not the row id.
- ASSUMPTION: a design pull request is merged when `pr_merge_sha` is some.
- ASSUMPTION: the fake resolves a ref as `main`, the current default head, a
  merge sha, a pull request's head sha or `feature/<issue>`. Any other ref
  fails.
- ASSUMPTION: `pass` returns `Ok` when nothing fails. After a failed read it
  may return `Ok` or `Err`.
- ASSUMPTION: a pass after a feature was dropped removes its rows and links,
  also when no head moved.
- ASSUMPTION: no test says how dropped or left-out stories count.

## Owner answers

- Owner's note on the rejected first attempt: CI had not started (GitHub
  billing), the spending limit is raised, run the Test step again.

## Next

- Read stories and feature states live in `read`: the status tests change
  them after one pass and read again.
- A failed read of a merged feature's `feature.md` must be tried again while
  no head moves, so the default head alone cannot mark it as read.
- The default branch's rows are replaced only when both files were read.
- Rows of `requirement_heads` hold the sha that `main_head` or `pr_head_sha`
  gave.
