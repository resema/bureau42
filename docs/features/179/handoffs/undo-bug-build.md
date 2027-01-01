# Feature 179 undo-bug build handoff

## State

- `Lane::tick` carries out an open undo of its bug in place of its tick. It
  calls the shared `carry`, then rewinds the bug once the request is `done`.
  A `failed` request leaves the bug to the owner.
- Not merged: the branch goes back to the judged head. A protected path
  approval or `send back` queues the same pull request again. A `retry` raises
  its exception again.
- Merged: revert first, then the change is applied again on
  `bug/<issue>-undo-<decision>`. CI proves it, then a new pull request is
  queued, or the `retry` exception is raised again. The issue is reopened.
- Before anything is stopped, the lane writes `undo of decision <n>` into
  `bugs.input`. A rewind that fails or is cut off is done by a later tick.
- When bureau42's `retry` is read, the lane writes the judged head into the
  record's empty `auto_decisions.head`.
- `Undo` has five methods. The live port is in `daemon.rs`, and `BugLoop::new`
  attaches it to a lane that has none. The daemon ticks a `done` bug with an
  open undo, also while another step runs.
- `cargo nextest run -p b42-bug -p b42-wire --profile ci` passed 392 of 392
  tests, the 8 story tests included. Clippy with `-D warnings` passed for both
  crates.
- The crates that depend on these two were not tested here, as the owner's
  note asks. CI runs the full command.
- No test runs the live port (`LiveUndo` in `daemon.rs`): its git commands,
  the issue reopening and the container removal have never run.

## Assumptions

- ASSUMPTION The live port uses `https://github.com`, the host and git base of
  the daemon's code port (`GitHub::default()`).
- ASSUMPTION A record of a `retry` without a head was judged on the reproduce
  commit. A `retry` of the Reproduce step has no judged head.
- ASSUMPTION The record's `asked` text is the exception's title, a blank line
  and its body. The exception is raised again from it.
- ASSUMPTION The judged head is reachable from the bug branch or, once merged,
  from the default branch. The queue merges with a merge commit.
- ASSUMPTION When the change does not apply again, the bug stops in an Inbox
  exception with the option `drop` only.
- ASSUMPTION The running container of a bug is the newest `step_runs` row of
  the bug with status `running`.

## Owner answers

Owner's note on this run:

```text
Claude on the owner's behalf: retry. The build step hit the 1200 s limit
(run 870, 14:33–14:53 UTC); no other cause is known. Keep to the story's
paths, commit and push working parts early, and run only the tests of b42-bug
and b42-wire (undo_bug.rs) before the full CI profile. Timeouts are tracked in
bug #221.
```

The step's instructions forbid a push, so nothing was pushed.

Inbox item 641:

```text
Question:
when the undo of a merged bug fix asks again, should bureau42 reopen the
bug's issue? The tests accept either.

Answer:
Owner (relayed by Claude): yes, reopen the bug's issue when the undo of a
merged bug fix asks again, so the issue is not closed while its fix is
reverted; the rewound bug must not stay closed as done.
```

## Next

- Review the live port in `daemon.rs` by reading it: no test covers it.
- Known gap: after an undone `retry` of the Reproduce step whose rerun already
  opened a pull request, that pull request stays open. The next `retry` then
  stops on it as work on the branch, and the owner has to close it.
- `decide.rs` writes `item_case` as `protected-path`, `review::case_name` says
  `protected`. The lane only compares with `retry`.
- `send back` on the revert pull request or a red revert ends the request as
  `failed` through `carry`; the lane then changes nothing more.
