# Fix #448: rerun main's CI when the red is not on the fix's tests

## State

- Both tests in `crates/b42-bug/tests/bug448.rs` pass.
- One older test fails, so CI will be red on this commit:
  `sys8_red_main_after_the_merge_offers_only_drop`
  (`crates/b42-bug/tests/lane.rs:278`). It expects the detail `dropped` after
  dropping a red main; this bug asks for the "fix merged" text there.
- Ran `cargo nextest run --profile ci --no-fail-fast` for `b42-bug`,
  `b42-wire`, `b42`, `b42-board`, `b42-acceptance`, `b42-feature`, `b42d` and
  `b42-queue`: 1529 run, 1528 passed, 1 failed (the one above). The count
  includes one temporary test, see below. `cargo clippy` on `b42-bug` and
  `b42-wire` with `-D warnings` is clean.
- The "CI red on main after the merge" item now offers `rerun` and `drop` when
  every failed test is in the report of the commit before the merge and in no
  file of the pull request. Otherwise it offers only `drop`, as before.
- `rerun` calls `restart_ci` on the merge commit and goes back to `queued`.
  Green ends `done`; no step runs again.
- The same failure text as before is not taken as the rerun's result until CI
  was seen pending, or `ci_timeout` has passed.
- A rerun that does not finish within `ci_timeout` offers `rerun` again.
- Dropping a merged fix sets the detail to
  `dropped: fix merged; dropped after a red main`, or
  `dropped: fix merged; dropped after CI on main did not finish`.
- `b42-wire` (`daemon.rs`, `question.rs`) now counts `dropped: ...` details as
  dropped in the two places that matched only `dropped`.
- A temporary test checked the old red result, a second red after a rerun, the
  timeout and the drop. It passed and is not committed, as a fix may not add
  tests. No committed test covers these, or the call of `restart_ci`.
- `/home/claude/.cargo` was not writable, so cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: "did not add or change" is judged by file. A failed test in a
  file the pull request changed gets no rerun, even if that test was not
  edited.
- ASSUMPTION: a failed test that no earlier report holds may be the fix's, so
  it gets no rerun. The same holds for a red without failed tests (a build
  that broke).
- ASSUMPTION: a Rust unit test inside a `src` file is not matched to its file,
  so it can get a rerun although the pull request changed that file.
- ASSUMPTION: "live" needs no check of its own: green CI on main is enough for
  `done`.
- ASSUMPTION: the option is named `rerun`, not `retry`, so that it is not
  treated as a retry of a step (bureau42 can answer those by itself).
- ASSUMPTION: "the board says" is met by the bug's detail. The board's list of
  open bugs still leaves dropped bugs out.
- ASSUMPTION: the `drop` on Inbox 697, given on the owner's behalf, is not an
  owner answer and decides nothing here.

## Owner answers

Inbox item 720:

```text
Question:
TEST CHANGE: crates/b42-bug/tests/lane.rs:278: expect the detail `dropped: fix merged; dropped after a red main` instead of `dropped`, because the fix in that test is merged.

Answer:
yes. Claude on the owner's behalf: at crates/b42-bug/tests/lane.rs:278 expect 'dropped: fix merged; dropped after a red main'. It checks a more precise text than before, nothing less. Also: the rerun path (old red result, second red after a rerun, CI timeout, drop, the restart_ci call) has no committed test, only your temporary one. Commit that temporary test in crates/b42-bug/tests/bug448.rs as a further test change; this answer approves it, since it only adds checks.
```

## Next

- QUESTION: TEST CHANGE: crates/b42-bug/tests/lane.rs:278: expect the detail
  `dropped: fix merged; dropped after a red main` instead of `dropped`, because
  the fix in that test is merged.
- Bug #403 stays as it is: nothing rewrites a bug that is already dropped.
- The flaky test itself is #440.
