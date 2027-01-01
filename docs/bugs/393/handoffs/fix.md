# Fix handoff, bug #393

## State

An approved Resolve answer now sends the story back on its own branch.

- A queued story with no queue entry first looks for a Resolve question,
  answered with a note starting `yes`, that says `back to Test` or
  `back to Build` (articles ignored) or is a `TEST CHANGE:` question.
- The story then goes to `building`, with the question and answer as input.
  Nothing is queued first.
- An approved `TEST CHANGE:` from Resolve starts the limited Test run on the
  story branch (no force push). Build always runs after it.
- Without a `TEST CHANGE:` question, Build runs directly.
- Each answer is acted on once (`questions.applied_at`, no new migration).
- `playbooks/resolve.md` tells Resolve how to word these questions.
  `playbooks/test.md` no longer says that only Build asked for the change.
- The code is in `crates/b42-bug/src/question.rs` and
  `crates/b42-feature/src/story.rs`. No test file in `tests/` changed; one
  unit test for the wording is added in `question.rs`.

Tests: `cargo nextest run --profile ci` for `b42-bug`, `b42-feature`, `b42`,
`b42-board`, `b42-wire`, `b42d`, `b42-queue` and `b42-acceptance`: 1409 run,
1409 passed, both named tests among them. Clippy on the two changed crates and
`cargo fmt --check` are clean apart from an `unused dependency b42-auto`
manifest warning, in a file this fix did not touch.

## Assumptions

- ASSUMPTION: "approves" means the note starts with `yes`, as for bug #366.
- ASSUMPTION: a Resolve question counts only when it says `back to Test` or
  `back to Build`, or has the `TEST CHANGE:` marker. A yes to any other
  Resolve question queues the pull request as before.
- ASSUMPTION: `back to Test` without a `TEST CHANGE:` question goes to Build.
  A full Test run would replace the branch, and no test file is named. Build
  can then ask for the test change.
- ASSUMPTION: after a Resolve test change Build runs even if CI would be green,
  because the owner's yes may also approve a code change. A Build with nothing
  to change commits only its handoff.

## Owner answers

none

## Next

- The fix takes effect once the running daemon has it.
- ASSUMPTION: story F234.10 has an open or newer Resolve question (Inbox 611).
  Inbox 561 is picked up only if its wording matches the rule above and it was
  answered with a note starting `yes`; I could not see the item. If it does not
  match, answer Inbox 611 with `yes`, provided its question says
  `back to Build` or is a `TEST CHANGE:` question.
- The pull request description is not rebuilt for the Build that follows, so
  its green proof stays the older one, as after a `send back` in the queue.
