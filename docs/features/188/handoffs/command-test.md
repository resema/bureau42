# Test command of #188: handoff

## State

- 8 tests in `crates/b42/tests/bug_start.rs` run the built `b42` on a
  TestSchema. All 8 fail: `b42 bug start` is an unknown subcommand.
- No stub and no production code. No existing test was changed.
- Only `--test bug_start` was run, and `cargo fmt --all -- --check` is
  clean. The other tests of the workspace were not run.
- The feature demo "a finished bug is refused" is
  `f188_a_finished_bug_is_refused`. Of "the plan window still holds" only
  the command's answer is covered; the runs need later stories.

## Assumptions

- ASSUMPTION: a successful answer goes to stdout, contains `first` and the
  bug as `#<issue>`. The repository name is not asked for.
- ASSUMPTION: the wait is printed in the words of `first::Wait`'s `Display`.
  The tests ask for `plan window` with the reset time, and for
  `the plan usage is not known yet` and `... cannot be read: <why>`.
- ASSUMPTION: "starts on the daemon's next pass" contains `next pass`, and
  an answer with a wait does not contain these words.
- ASSUMPTION: a refusal may print to stdout or stderr and exits with any
  code other than 0. It names `#<issue>` for a done or unknown bug, and both
  repositories for a number in two.
- ASSUMPTION: `--repo` takes the repository's name (`other`), as
  `first::choose` matches it. `owner/name` is not tested.

## Owner answers

none

## Next

- Add `Start { issue: i32, repo: Option<String> }` to `BugCommand` in
  `crates/b42/src/main.rs`; call `first::choose`, then `first::waits_for`.
- The window size for `waits_for` is `usage::window_pu_from_env()`.
- The tests set `B42_CONFIG` to a missing file and unset
  `B42_PLAN_WINDOW_PU`.
