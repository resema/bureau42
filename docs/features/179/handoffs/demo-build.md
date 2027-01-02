# Feature 179 demo build handoff

## State

- `daemon::lanes` is written: both lanes on the given ports, each with a live
  undo. `LiveUndo` now serves the feature lanes too (`UndoHost`), so they can
  revert, restore a branch and apply an undone change again.
- `b42d` runs `daemon::lanes`, with `with_gate` on the feature loop as before.
- `b42 auto replay` is NOT a command. Inbox 732 gave it to this story, but it
  needs `crates/b42` and `Cargo.lock`. An earlier attempt was rejected because
  its commit touched `Cargo.lock`, `crates/b42/Cargo.toml` and
  `crates/b42/src/auto.rs`, which are outside the story's paths. This commit
  leaves all of them alone. `b42_wire::auto::replay` itself is tested by
  `auto_demo.rs`.
- `b42-wire` and `b42d`: 235 of 235 tests passed, the 9 demo tests among them.
  `b42-acceptance`: 63 of 63 passed. Clippy on `b42-wire` and `b42d` with
  `-D warnings` finished without an error.
- `CARGO_HOME` was read-only, so `/tmp/cargo-home` was used.

## Assumptions

- ASSUMPTION The queue merges with a merge commit, so the judged head of a
  merged pull request is reachable from the default branch. To apply a change
  again, the first first-parent commit that contains the head is its merge.
- ASSUMPTION The path check of this step still holds although Inbox 732 widens
  the paths: the step's own story paths do not list the four files.
- ASSUMPTION The assumptions of `demo-test.md` hold for this build too.

## Owner answers

- Inbox item 732, by Claude on the owner's behalf: story demo adds
  `b42 auto replay`, with `crates/b42/src/main.rs`, `crates/b42/src/auto.rs`,
  `crates/b42/Cargo.toml` and `Cargo.lock` in its paths; follow `rules.rs`
  over `feature.md` where they differ. The first part is not carried out, see
  `## State`.
- Inbox item 647, by Claude on the owner's behalf: story demo builds the live
  `UndoHost` and passes it to `with_undo`.
- Owner, 2026-12-30 (`rules-build.md`): auto mode never approves a change to a
  protected path. The tests follow this.

Inbox item 738:

```text
Question:
`b42 auto replay` is still not a command, and the shadow run's replay check needs it. Inbox 732 gave it to story demo, but the step rejects a commit that touches `crates/b42` or `Cargo.lock`. Should the story's paths in `stories.toml` and in the step be widened by the four files of Inbox 732, or should a separate story or bug add the command?

Answer:
Claude on the owner's behalf: a separate bug adds the command: #460 (the bug lane has no story paths). This story does not add it and keeps to its paths; my answer on 732 is withdrawn. Finish the story with b42_wire::auto::replay tested as in auto_demo.rs. The reapply conflict without an Inbox item is bug #461; leave it out of this story. Follow rules.rs in f179.rs where feature.md differs.
```

## Next

- `UndoHost::reapply_branch` can only return an error. If the change no longer
  applies after its revert (a conflict), the undo is tried again on every pass
  and logged; no Inbox exception is raised. `feature.md` assumes one for a
  conflict. Changing this needs `crates/b42-feature`.
- No test runs the live `remove_container` or `restore_branch`.
- `feature.md` still says bureau42 answers a `crates/b42-queue/**` merge. The
  Accept step must follow `rules.rs` in `f179.rs`.
- QUESTION: `b42 auto replay` is still not a command, and the shadow run's
  replay check needs it. Inbox 732 gave it to story demo, but the step rejects
  a commit that touches `crates/b42` or `Cargo.lock`. Should the story's paths
  in `stories.toml` and in the step be widened by the four files of Inbox 732,
  or should a separate story or bug add the command?
