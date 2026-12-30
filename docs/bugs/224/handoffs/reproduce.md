# Bug #224: reproduce handoff

## State

Three tests show the bug. All three fail on the current code, each because the
Inbox body lacks the error lines. No product code is changed.

The tests are in `crates/b42-wire/tests/bug224.rs`:

- `bug224_a_failed_compile_is_quoted_not_the_log_tail`
- `bug224_a_failed_test_is_quoted_not_the_log_tail`
- `bug224_a_failed_lint_is_quoted_not_the_log_tail`

Each reads a stored log (`tests/fixtures/bug224-*.log`) through the GitHub
adapter with a fake `gh`, hands the CI status to the bug lane, and reads the
Inbox body. The test appends 300 lines of doc-test output and the `##[error]`
line, so the error lies before the 200 lines that are kept today.

Cause as read in the code: `failure` in `crates/b42-wire/src/github.rs` cuts the
`--log-failed` output to its last 200 lines (`tail` in
`crates/b42-bug/src/prompts.rs`). The error is gone before any lane sees it.

`cargo fmt --all --check` and clippy (`b42-wire`, tests, `-D warnings`) are
clean. Only the three new tests were run, not the whole workspace.

## Assumptions

- ASSUMPTION: the stored logs are written by hand in the shape of `gh run view
  --log-failed` output. The log of CI run 52306478815 was not fetched.
- ASSUMPTION: the compile log carries ANSI color codes, as `ci.yml` sets
  `CARGO_TERM_COLOR: always`. They are written `<ESC>` in the file and the test
  turns them into the escape byte. The test and lint logs are plain.
- ASSUMPTION: "not the tail" means the body shows at most 5 of the 100 trailing
  "Doc-tests" lines, which leaves room for context lines.
- ASSUMPTION: the excerpt may keep or strip the color codes and line prefixes.
  The tests only ask for text that is there either way.

## Owner answers

none

## Next

- The fix has to act where the log is cut, in the adapter. Changing only the
  lanes' `failure_text` cannot bring the lines back.
- The observed item is from the feature lane ("CI is red after Build"). The
  tests drive the bug lane ("CI is red after the fix"), which is cheaper to set
  up. Both lanes have their own `failure_text`, so check that the excerpt also
  reaches the feature lane.
- Both `failure_text` functions apply `tail` again. An excerpt of more than 200
  lines would lose its first errors there.
- Real logs are colored: `error:` reads `error<ESC>[0m:` in them, so matching
  has to strip the codes first.
- The same excerpt is the input of the retry run, so the fix helps that too.
- The fallback to the last lines is already covered by
  `sys3_ci_failure_brings_the_junit_tests_the_log_tail_and_the_run_url` in
  `crates/b42-wire/tests/forge.rs`. It must keep passing.
