# Accept #188: handoff

## State

- `crates/b42-acceptance/tests/f188.rs` has five new tests in `mod accept`, one
  per scenario of the demo. All pass: the feature does what the demo says.
  - `f188_first_from_the_command_line`: "first from the command line".
  - `f188_the_plan_window_still_holds`: "the plan window still holds".
  - `f188_the_board_names_it_until_it_starts`: "the board names it until it
    starts".
  - `f188_a_key_in_the_plan_tab`: "a key in the Plan tab".
  - `f188_a_finished_bug_is_refused`: "a finished bug is refused".
- The two tests that story `start-key` wrote into the same file are unchanged.
  The last run of the file was 7 of 7 passed, none skipped.
- `cargo clippy` with `-D warnings` on this test and `cargo fmt --check` on the
  crate are clean. The wider suite was not run; CI runs it.
- With `b42 bug start 2` taken out for one trial run, the first scenario failed:
  the story's run started first. The command was put back. The other scenarios
  had no such trial.

How the tests drive the feature:

- `b42 bug start` is the built binary.
- "The daemon makes its passes" is `BugLoop::pass` and `FeatureLoop::pass` with
  the real step runner and guards. The container runtime, GitHub and the feature
  Inbox are fakes.
- The key test runs the built `b42 plan` in a pseudo-terminal (`script`), types
  `j` and `s`, so the pane's own key handling and writer are used.
- "`b42 board`" is what that command loads and draws (`load_board`,
  `frame_text`), not the running terminal program.

## Assumptions

- ASSUMPTION: the daemon's two lane loops stand for "the daemon". `b42d` itself
  is not started, as it needs GitHub and Docker.
- ASSUMPTION: "the Plan tab" with the list `bugs` is the pane of `b42 plan`. The
  `start-key` test in the same file covers `plan-selected`.
- ASSUMPTION: the tests run on Linux with util-linux `script`, as in the agent
  image. The key test would not work with the `script` of macOS.
- ASSUMPTION: "names #2 as first" means a line of the board with both "first"
  and "#2"; "no longer does" means no line with "first".
- ASSUMPTION: "nothing changes" means the stored bugs, choice, runs and Inbox
  items stay as they were.
- ASSUMPTION: "the existing tests stay" covers the two `start-key` tests in
  `f188.rs`, so two scenarios are tested twice.

## Owner answers

none

## Next

- Independence: `f188.rs` already held the two `start-key` tests, and I read
  them before adding to the file. The `start-key` handoffs, which I also read,
  name other story tests; I did not open those. The new tests share only
  `tests/common` with what was there.
- The two older tests can be removed later if one test per scenario is wanted.
