# Handoff: answer-gate, Build step (feature #201)

## State

Built. No lane calls `gate` or `answers` yet.

- `question.rs`: `gate` and `answers`, and the writer of the answer blocks.
- `CodeHost::commit_file`: the default is an error; the fake and GitHub commit
  only if the file is still as read. GitHub also sends the blob `sha`, so a
  change between its read and its write is refused.

Checks: `cargo nextest run --workspace --profile ci` (1332 passed, 4 skipped),
`cargo clippy --all-targets -- -D warnings` and `cargo fmt --all --check` pass.

## Assumptions

- ASSUMPTION: one handoff is the unsettled rows of a work with the same step,
  branch and path.
- ASSUMPTION: a failed write of one handoff does not make `gate` return `Err`.
  It prints the error, returns `held` and goes on, so `wrote` still tells of
  the other handoffs. Database errors while reading the rows are an `Err`.
- ASSUMPTION: the stored copy is replaced only while its `handoff_step` is the
  asking step. If it is a newer step's and there is no file, the answer is in
  no handoff text; `answers` still returns it.
- ASSUMPTION: a block counts as written when the line `Inbox item <id>:` stands
  outside fences under `## Owner answers`.
- ASSUMPTION: a lone `none` also means `None.` or `- none`.
- ASSUMPTION: `answers` returns the same blocks as the file has, in the order
  of the item ids.
- ASSUMPTION: the commit message is `Owner answers: inbox item <ids>`.

## Owner answers

none

## Next

- A lane calls `gate` at each gated point and rebuilds the pull request
  description when `wrote` is true, also when `held` is true.
- `wrote` is not stored. A lane that stops between `gate` and the rebuild does
  not hear of it again.
- A commit by `gate` moves the branch head. A lane that keeps a `head_sha` has
  to read the head again.
- GitHub passes the file as one argument of `gh`. Linux limits one argument to
  128 KiB, so a handoff with very long notes (about 95 KiB of file) cannot be
  committed and keeps the work held. No test covers this.
