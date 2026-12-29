# Fix #202: a waiting queue entry is no longer reported as stuck

## State

- The queue part of `b42::stuck::look` (`crates/b42/src/stuck.rs`) has two
  more rules:
  - A `queued` entry is not reported while an entry of the same repository
    added before it is `updating` or `checking`. While a queue run holds the
    repository, any entry in flight hides it.
  - An entry in `checking` is reported after 60 minutes (`QUEUE_CI`) instead
    of 30 while a queue run holds the repository. With no run it stays at 30.
- "A run holds the repository" is read from the queue's advisory lock in
  `pg_locks`: `b42_queue::run_holds` (`crates/b42-queue/src/engine.rs`).
- An `updating` that never ends is reported after 30 minutes, as before. An
  entry whose Inbox item is open still shows as waiting.
- SYS-74 in `docs/requirements/system.md` says the new rules.
- Checked again on 2026-12-29 at 4919e2d: the fix was already there, so no
  code changed in this run. Only this handoff changed.
- After `b42-postgres`, `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1149 tests passed, 1 skipped, the two `sys74_bug202_*`
  tests among them. `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo fmt --all --check` are clean.
- No test file changed in this run.
- The CI output given to this run was one line, `The fix step produced no
  commit.`, with no test output. The two named tests did not fail here.

## Assumptions

- ASSUMPTION: 60 minutes fits a normal CI run (24, 26 and 50 minutes on
  2026-12-27, three runs).
- ASSUMPTION: a `checking` entry under a held lock waits for CI. The check
  does not ask GitHub, so the item names no CI run.
- ASSUMPTION: `queued` entries with nothing in flight are each reported, as
  the older tests expect, even though only the first is next.

## Owner answers

none

## Next

- QUESTION: Should the queue's own wait for checks be raised above 30
  minutes, as a separate bug? By the code (`RunOpts::default()`,
  `engine.rs`), a CI run of 50 minutes fails the entry with `timed out
  waiting for checks`. This was not changed or run here.
- Because of that timeout, the 60-minute limit is reached under the daemon
  only when the queue run itself hangs. A dead run frees the lock, so its
  entry is reported after 30 minutes.
- No new test covers "a run that ended without the queue noticing" or a
  `checking` entry past 60 minutes under a held lock.
