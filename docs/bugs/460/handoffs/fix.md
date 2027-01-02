# Handoff: Fix of #460

## State

- `b42 auto replay --since <time> [--until <time>] [--item <id>...]
  [--bar <percent>] [--critical <id>...]` exists. It runs
  `b42_wire::auto::replay` with the deciding run, `LiveGitHub` and
  `ReleasedBuild`, as `b42d` builds them, prints `render()` and exits with
  `exit_code()`.
- Changed: `crates/b42/src/auto.rs`, `crates/b42/Cargo.toml` (one line,
  `b42-wire.workspace = true`) and `Cargo.lock` (one line, `b42-wire` in the
  dependencies of `b42`). No third-party crate or version changed.
- `cargo nextest run -p b42 --profile ci`: 316 tests, all pass, both
  `bug460_*` tests among them. No workspace crate depends on `b42`.
- `cargo clippy -p b42 --all-targets -- -D warnings` and `cargo fmt --check`
  are clean. Cargo ran with `CARGO_HOME` in `/tmp`, because the default one
  was not writable.
- No real replay with an agent run, Docker or GitHub was tried. The tests
  cover a span with one `stuck` item only, with and without `--bar`;
  `--until` is passed in them, `--item` and `--critical` are not.

## Assumptions

- ASSUMPTION: the flags are those of the spec of story `replay` in
  `docs/features/179/stories.toml`. `--item` and `--critical` take one or
  more ids and may be repeated.
- ASSUMPTION: Inbox 664 and 732 allow the change of `Cargo.toml` and
  `Cargo.lock`. The yes to 664 in the feature handoff is from "Claude on the
  owner's behalf", not the owner's own word. I did not read 732.

## Owner answers

none

## Next

- `Cargo.toml` and `Cargo.lock` are protected paths, so the merge waits for
  the owner.
- For the replay check of F179's shadow run, use the `b42` of a deployed
  release. The running build is read from the binary's path; any other build
  leaves deploy items open ("the running build is not known"), which counts
  as safer.
- A replay that runs agents needs Docker, the Keychain item and GitHub
  access, as `b42d` does, and uses plan usage.
- The shift-left ideas in the bug text are not part of this fix.
