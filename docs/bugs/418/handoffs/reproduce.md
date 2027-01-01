# Bug 418 reproduce handoff

## State

Two new tests fail and show the bug. No product code changed.

- `crates/b42-auto/tests/decide.rs`,
  `f179_a_retry_records_the_head_of_the_branch`: the record of a `retry` has
  `head` `None`, the test expects the head of the fake pull request.
- `crates/b42-feature/tests/undo.rs`,
  `f179_undo_of_a_retry_by_the_pass_puts_the_branch_back`: the real pass
  answers `retry` for a failed Design, then the owner undoes it. The lane
  restores no branch.

Run with `cargo nextest run --profile ci` for `b42-auto`, `b42-feature` and
their dependents (`b42`, `b42-acceptance`, `b42-board`, `b42-bug`,
`b42-wire`, `b42d`, `b42-queue`): 1608 tests, 1606 passed, only these two
failed. `cargo fmt --all --check` is clean.

`CARGO_HOME` (`/home/claude/.cargo`) was not writable, so cargo ran with
`CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION The head may come from `GitHub::head`, `GitHub::pull` or a new
  port. Both fakes give the same head for the first two. A new trait method
  must be added to the fakes in both test files.
- ASSUMPTION `fingerprint` stays null for a `retry`, as Inbox 638 says. The
  first test checks it.
- ASSUMPTION The code-doc note that the bug asks for is left to the fix; no
  test checks it.

## Owner answers

Inbox 638, as quoted in `docs/features/179/handoffs/undo-feature-test.md`. It
mentions bureau42 as the one who decides; its author line is the owner's.

```text
Owner (relayed by Claude): go back. When bureau42 decides `retry`, record the
branch head at decision time in auto_decisions.head (fingerprint stays null;
no migration; add a code-doc note that for a retry `head` is the head before
the rerun, since migration 0045's comment says 'null where no diff was
judged'). On undo with nothing merged, reset the branch to that head (story
undo-feature spec: 'Where nothing was merged the branch goes back to the
judged head'; SYS-98 'stop the work it let through that is not merged'). Where
a decision has no recorded head (decided before this change), keep the branch
as it is and say so in the raised item. The bug lane (story undo-bug) does the
same.
```

## Next

- The live `GitHub::head` (`crates/b42-wire/src/auto.rs`) reads the head of a
  pull request. Its `pull_of` fails with "the item has no pull request" where
  the thing has none. A `retry` can be about a branch with no pull request, so
  calling it as it is could leave such items to the owner instead of retrying.
  The tests do not cover this case or the live adapter.
- The bug lane falls back to `red_sha` when a `retry` has no head
  (`crates/b42-bug/src/lane.rs`, `rewind`). With a recorded head it uses that.
