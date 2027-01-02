# Feature 179 demo test handoff

## State

- Added 9 tests in `crates/b42-wire/tests/auto_demo.rs`, one per scenario of
  feature.md "Acceptance demo".
- Stub, added lines only: `crates/b42-wire/src/daemon.rs` has `struct Lanes`
  and `fn lanes` (body `todo!()`).
- All 9 fail on that stub, and only on it: every test builds its daemon with
  `lanes`.
- Much of the behaviour is on the default branch already. The tests for the
  deploy, the waiting ADR and StR, the time, the replay and others fail only
  because the daemon's wiring cannot be built outside `b42d`. The real loose
  end is the feature lanes' undo: nothing live implements `UndoHost`, and
  `b42d` never calls `with_undo`.
- I checked the tests against a throwaway `lanes` with a live `UndoHost`: all
  9 passed, 5 runs in a row. That code is removed and not committed.
- With the stub, `b42-wire` and `b42d` ran 235 tests: 226 passed and the 9 new
  ones failed. `b42-acceptance` passed 63 of 63 after `cargo build -p b42 -p
  b42d`. Clippy reports nothing in the new test file.
- `CARGO_HOME` was read-only, so `/tmp/cargo-home` was used.
- Three scenarios differ from feature.md, because auto mode never approves a
  protected path (owner, 2026-12-30, `rules.rs`):
  - "a bug fix": the item stays open, the owner approves, the fix merges;
  - "review and undo": bureau42's approval is recorded by the test, not made
    by a pass. The queue, the lanes and the undo are real;
  - "replay": the two protected merges must not be `approve` and not be
    `different`; `send back` is not required.

## Assumptions

- ASSUMPTION The daemon's wiring is `daemon::lanes(pool, bug_ports,
  feature_ports, git_base) -> Lanes { bugs, features }`, so that the demo runs
  what `b42d` runs.
- ASSUMPTION "The board shows" is checked as the switch state the board reads
  (`switch::state`, `is_on`). `b42-wire` cannot render the board;
  `crates/b42-board/tests/auto.rs` does.
- ASSUMPTION `b42 auto on`, `review`, `keep`, `undo`, `off` and `replay` are
  checked through the library functions the commands call.
- ASSUMPTION "2 minutes pass" is done by moving the stored times back.
- ASSUMPTION The revert is checked as a push of `undo/<n>` and its queue entry
  and pull request. The fake code host does not write to the remote, so the
  test makes the merge and the revert commit itself.

## Owner answers

- Owner, 2026-12-30, on the rules pull request (`rules-build.md`):
  `PROTECTED_FILES` covers every `ask` glob, so auto mode never approves a
  change to a protected path.
- Inbox item 431, by Claude on the owner's behalf: every protected-path merge
  that touches an `ask` glob, `crates/b42-queue/**` included, waits for the
  owner; change both scenarios of `feature.md`.
- Inbox item 510, by Claude on the owner's behalf: SYS-94 and `feature.md`
  stay out of date for now; a later docs change updates them.
- Inbox item 647, by Claude on the owner's behalf: story demo builds the live
  `UndoHost` and passes it to `with_undo`.

Inbox item 732:

```text
Question:
`b42 auto replay` is not a command yet. Item 664 allowed adding it, but `crates/b42` is outside this story's paths. Which story adds it? The shadow run's replay check needs it.

Answer:
Claude on the owner's behalf: this story (demo) adds it. For this story, crates/b42/src/main.rs, crates/b42/src/auto.rs, crates/b42/Cargo.toml and Cargo.lock are in its paths: add b42-wire to crates/b42, add Replay to AutoCommand, and call b42_wire::auto::replay as the replay story built it (Inbox 664). Cargo.toml and Cargo.lock are protected paths: the merge waits for the owner. Also follow rules.rs over feature.md where they differ (auto mode never approves a protected path).
```

## Next

- Build `lanes` and have `b42d` use it (`with_gate` on `lanes.features` as
  today). It needs:
  - a live `UndoHost` from `LiveReverter::from_host` and the git steps of
    `LiveUndo`, handed to `FeatureLane::with_undo` and
    `FeatureLoop::with_undo`;
  - `git_base` for the bug lane's undo too: `BugLoop::new` would else attach
    one for `https://github.com`.
- `UndoHost::reapply_branch` gets no merge commit. The live one has to find the
  merge of `head` on the default branch itself.
- No test runs `remove_container` or the live `restore_branch`.
- feature.md still says bureau42 answers a `crates/b42-queue/**` merge. The
  Accept step writes `f179.rs` from it and must follow `rules.rs`, else its
  test cannot pass.
- QUESTION: `b42 auto replay` is not a command yet. Item 664 allowed adding it,
  but `crates/b42` is outside this story's paths. Which story adds it? The
  shadow run's replay check needs it.
