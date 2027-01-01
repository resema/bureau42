# Handoff: Build of 179/replay

## State

- **The command `b42 auto replay` does not exist yet.** The library and the
  live ports are built; the CLI is not. The crate `b42` does not depend on
  `b42-wire`, and `crates/b42/Cargo.toml` is outside the story paths.
  `main.rs` and `auto.rs` are unchanged.
- Built: `b42_auto::replay` (span, verdicts, report, exit code, printed text)
  and `b42_wire::auto::replay` with the deciding run and a live judge of
  free-text answers.
- The 15 tests of the story pass. So do all 1581 tests of `b42-auto` and of
  every crate that depends on it. Clippy (`-D warnings`) and `cargo fmt
  --check` are clean on `b42-auto` and `b42-wire`.
- `decide.rs` is outside the story paths, and its gate is private. So
  `replay.rs` repeats the steps of the pass that lead to a proposal. A change
  of the gate has to be made in both files; no test catches a drift.
- The lanes unlink an item from its record once they read the answer. Such an
  `intent`, `cut` or `retry` item cannot be classified. The replay lists it as
  `not replayed`, with no verdict and no part in the share. Counted as safer,
  as the pass would treat it, it would raise the share without any run.
- The live judge has no test: no test of `b42-wire` has a free-text item.

## Assumptions

- ASSUMPTION: only answers with `answered_by = 'owner'` are replayed. Offers
  that bureau42 closed itself are no measure.
- ASSUMPTION: a `--critical` item without a verdict (not in the span, or not
  replayed) misses. A counted `stuck` item does not.
- ASSUMPTION: a run refused by the usage guard, or a judge that fails, leaves
  the item `not replayed`, and `--bar` is then missed.
- ASSUMPTION: any other failure of a run or of GitHub reads as safer, as in
  the pass. The printed line says why.
- ASSUMPTION: a marked free-text question is put to the deciding run, although
  the pass leaves `question` items. The run is told to write its text in
  `note`. The rules over files do not apply to it.
- ASSUMPTION: the "judge of the pass" for free text is a second restricted run
  of the step `decide`, with a prompt in `b42-wire` (playbooks are outside the
  story paths).
- ASSUMPTION: the once-only limits of a period (one retry, one send back) and
  the check for a moved head are left out: a replay writes nothing.
- ASSUMPTION: items run one after the other, not three side by side.

## Owner answers

Inbox item 664:

```text
Question:
may `crates/b42/Cargo.toml` and `Cargo.lock` be changed, so that `b42 auto replay` can be added? Without it the spec is not met.

Answer:
Claude on the owner's behalf: yes. Add b42-wire (workspace = true) to crates/b42/Cargo.toml and let Cargo.lock change only for that; no new third-party crate, no version change. Then build the CLI as you describe (Replay in AutoCommand, DecidingRun::from_env, LiveGitHub, ReleasedBuild as b42d does, print render(), return exit_code()). Both files are protected paths (bureau42.toml 'ask'), as is crates/b42-auto/**, so the merge asks the owner; say in the PR that the only manifest change is that one line.
```

Inbox item 665:

```text
Question:
a real replay may list most `intent`, `cut` and `retry` items as `not replayed`, because their record no longer holds them. Should a further story find their record another way?

Answer:
Claude on the owner's behalf: not in F179. Keep 'not replayed' out of the share, as you did (counting them as safer would raise it without a run), and print their count next to the share and per case (intent, cut, retry), so a reader sees how much of the critical set the share covers. Finding their record another way is filed as #425 (point 2).
```

Inbox item 666:

```text
Question:
should `decide.rs` offer the judging of one item to both the pass and the replay, in place of the repeated code?

Answer:
Claude on the owner's behalf: yes, but not in this story: decide.rs is outside your paths. Filed as #425 (point 1): decide.rs offers the judging of one item, and both the pass and the replay call it. Until then, guard against drift within your paths: add a test in crates/b42-auto/tests/replay.rs that gives the same items to the pass and to the replay, with the same fake deciding run, and checks that both reach the same proposal and the same 'left' reasons.
```

## Next

- To add the CLI: add `b42-wire` to `crates/b42/Cargo.toml` (and
  `Cargo.lock`), add `Replay` to `AutoCommand`, build `DecidingRun::from_env`,
  `LiveGitHub` and `ReleasedBuild` as `b42d` does, call
  `b42_wire::auto::replay`, print `render()`, return `exit_code()`.
- Read a real replay with care. The run clones today's default branch, which
  may already hold the answer or the merged change. A pull request may have a
  newer head than the one the owner judged.
- Each item costs one run, a free-text item up to two.
- QUESTION: may `crates/b42/Cargo.toml` and `Cargo.lock` be changed, so that
  `b42 auto replay` can be added? Without it the spec is not met.
- QUESTION: a real replay may list most `intent`, `cut` and `retry` items as
  `not replayed`, because their record no longer holds them. Should a further
  story find their record another way?
- QUESTION: should `decide.rs` offer the judging of one item to both the pass
  and the replay, in place of the repeated code?
