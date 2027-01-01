# Reproduce handoff, bug #387

## State

I made the approved fixture changes from Inbox items 616 to 622. I did not
touch product code or any assertion.

- `crates/b42-feature/tests/sched.rs`: specs of features 3 and 4 on the fake
  main, and a succeeded `test` row in `step_runs` for each story that the two
  `satisfied` tests set by SQL.
- `crates/b42-feature/tests/pause_sched.rs`: specs of features 3 and 4.
- `crates/b42-feature/tests/question_story.rs`: spec of feature 3.
- `crates/b42/tests/bug259.rs`: spec of feature 3.
- `crates/b42-acceptance/tests/f188.rs`: spec of feature 10.
- `crates/b42-acceptance/tests/f201.rs`: spec of feature 5.
- `crates/b42-wire/tests/gate.rs`: spec of feature 3.

Each spec is a title line in the fake's `files`, as `bug387.rs` does it.

The fix is already in this tree (`rows_hold` in
`crates/b42-feature/src/sched.rs`). The two tests in `bug387.rs` were added by
an earlier Reproduce run and are unchanged.

Test results:

- `cargo fmt --all --check` is clean after `cargo fmt --all`.
- Whole workspace, with `--no-fail-fast`: 1959 run, 1951 passed, 8 timed out,
  4 skipped. The timeouts were in `rehearsal_run` and `report` of `b42`.
- Those two test files run again with one thread: 14 of 14 passed.
- The default cargo cache is read-only here, so I set
  `CARGO_HOME=/tmp/cargo-home`.
- I did not run clippy.

Which path set F367's stories `satisfied`, from reading the code (earlier
Reproduce run, not checked again):

- Only `StoryLane::satisfied` (`story.rs`) writes `satisfied`. It follows a Test
  run and saves a handoff. F367's stories had none.
- The scheduler sets `started_at` before a first run, and F367 had none.
- No Inbox answer writes `satisfied`.
- `planned` is set only by `merge_plan` (`cut.rs`), after the plan pull request
  is merged. The issue says no spec PR exists.

## Assumptions

- ASSUMPTION: F367's rows were written outside bureau42's lanes, by hand or by
  another program with database access. Nobody in these runs saw the live
  database or the rows kept outside git.
- ASSUMPTION: the 8 timeouts came from load during the full run, since the same
  tests passed when run again.

## Owner answers

All answered by Claude on the owner's behalf.

- Inbox item 610: an Inbox item is required; keep both tests in `bug387.rs`;
  give fixtures a spec and a Test run without weaker assertions.
- Inbox items 616 to 622: "yes", approved as asked, one item per test file
  listed under State. "Fixture only [...]; no assertion changes or weakens."
- Inbox item 623: `accept` or `check again` is enough for a missing spec; do not
  build a `reset` that shapes the feature again in this bug.

## Next

The approved test changes are in. Item 623 asks for no further change to the
options of the Inbox item. See `fix.md` for what the fix does and what it
assumes.
